# Plan 2: OpenAI-Compatible HTTP Backend

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add a real HTTP LLM backend that talks the OpenAI `/v1/chat/completions` protocol (covering OpenAI, DeepSeek, TogetherAI, Cerebras, etc.), wired into the existing `LlmBackend` trait so `AgentBundle` can use it without changes.

**Architecture:** Four-axis decomposition inspired by OpenNoval's `packages/llm`:
- `Protocol` (OpenAIChat) — request body shape + SSE event state machine
- `Endpoint` — `baseURL` + `path` (default `https://api.openai.com/v1/chat/completions`)
- `Auth` — Bearer token (explicit `api_key` > `OPENAI_API_KEY` env)
- `Framing` — SSE byte stream → string frames

A new module `engine::modules::openai_backend` composes the four axes and implements `LlmBackend`. The existing `MockBackend` stays as the default; the new backend is gated behind a new `agent-openai` feature.

**Tech Stack:** `reqwest` (HTTP client, rustls TLS, streaming), `tokio` (async runtime, already present), `eventsource-stream` (SSE framing), `serde` / `serde_json` (already present).

**Reference spec:** [`docs/superpowers/specs/2026-06-08-agent-first-class-design.md`](../specs/2026-06-08-agent-first-class-design.md) — §4.1, §4.2, §4.7.

---

## Plan Decomposition (Context)

Plan 0 laid the kernel + Module system. Plan 1 added the runtime Agent. Plan 2 swaps the in-memory `MockBackend` for a real HTTP provider while preserving the `LlmBackend` trait contract.

**Plan 2 deliverable:** With `OPENAI_API_KEY` set and the `agent-openai` feature on, a real `AgentBundle` can call a real LLM and execute a Tool. Without the key, `MockBackend` is the only path (Plan 1 behavior unchanged).

---

## Task 2.0: Verify Plan 1 still passes

**Files:** none

- [ ] **Step 1:** Run `cargo build --features agent-module` — must succeed
- [ ] **Step 2:** Run `cargo test --features agent-module` — must show 41 passing (40 lib + 1 binary)

---

## Task 2.1: Plan + feature gate

**Files:**
- Modify: `Cargo.toml`

Add `agent-openai` feature and the two new optional deps.

- [ ] **Step 1:** Add to `[dependencies]`:

```toml
reqwest = { version = "0.12", default-features = false, features = ["rustls-tls", "stream", "json"], optional = true }
eventsource-stream = { version = "0.2", optional = true }
```

- [ ] **Step 2:** Add to `[features]`:

```toml
# Real LLM backend (Plan 2)
agent-openai = ["agent-module", "dep:reqwest", "dep:eventsource-stream"]
```

- [ ] **Step 3:** Add to `[dev-dependencies]`:

```toml
# httpbin / wiremock-like recording could go here in Plan 2.9; for now nothing.
```

- [ ] **Step 4:** Run `cargo build --features agent-module` — must succeed (no-op for the new feature yet)

---

## Task 2.2: Strengthen LlmError to typed enum

**Files:**
- Modify: `src/engine/kernel/agent_core/error.rs`

`LlmError` is already a typed enum; expand its surface with the variants the OpenAI backend needs (mirror OpenNoval's `LLMError` reasons: `Authentication`, `InvalidRequest`, `ContextOverflow`, `RateLimited`, `Network`, `Server`, `Cancelled`).

- [ ] **Step 1:** Replace the file with:

```rust
//! AgentError and LlmError (Plan 2: typed reasons mirroring OpenNoval's
//! `LLMError`).

use thiserror::Error;

#[derive(Debug, Error)]
pub enum AgentError {
    #[error("backend error: {0}")]
    Backend(LlmError),
    #[error("tool '{name}' failed: {source}")]
    Tool { name: String, source: Box<dyn std::error::Error + Send + Sync> },
    #[error("parse error: {0}")]
    Parse(String),
    #[error("timeout after {0:?}")]
    Timeout(std::time::Duration),
}

/// Reason an LLM call failed. The `_tag` is stable; pattern-match on it
/// in callers (`match e { LlmError::RateLimited { .. } => ... }`).
#[derive(Debug, Error)]
pub enum LlmError {
    #[error("rate limited, retry after {retry_after:?}")]
    RateLimited { retry_after: std::time::Duration },
    #[error("authentication: {0}")]
    Auth(String),
    #[error("invalid request: {0}")]
    InvalidRequest(String),
    #[error("context overflow: used={used} max={max}")]
    ContextOverflow { used: usize, max: usize },
    #[error("network: {0}")]
    Network(String),
    #[error("server 5xx: {0}")]
    Server(String),
    #[error("invalid provider output: {0}")]
    InvalidProviderOutput(String),
    #[error("cancelled")]
    Cancelled,
}
```

- [ ] **Step 2:** Run `cargo build --features agent-module` — must succeed
- [ ] **Step 3:** Run `cargo test --features agent-module --lib engine::kernel::agent_core::error` — no tests, must compile
- [ ] **Step 4:** Commit (skip if not in a git repo)

---

## Task 2.3: SseTransport (SSE byte stream → String frames)

**Files:**
- Create: `src/engine/kernel/agent_core/transport.rs`
- Modify: `src/engine/kernel/agent_core/mod.rs`

- [ ] **Step 1:** In `mod.rs`, add `pub mod transport;` and re-export the SSE helper

- [ ] **Step 2:** Create `transport.rs` with:

```rust
//! HTTP + SSE transport plumbing used by real LLM backends (Plan 2).
//!
//! Kept in `kernel` because it has no provider-specific logic — any
//! `LlmBackend` that returns a reqwest `Response` byte stream can plug in.

use std::time::Duration;

use bytes::Bytes;
use futures::Stream;
use serde::{Deserialize, Serialize};

/// One decoded Server-Sent-Events frame (the contents of a `data:` line).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SseFrame {
    pub event: Option<String>,
    pub data: String,
    pub id: Option<String>,
}

/// Async byte stream of SSE frames, produced from a `reqwest::Response` body.
pub type SseByteStream =
    std::pin::Pin<Box<dyn Stream<Item = Result<Bytes, std::io::Error>> + Send>>;

/// Default per-frame read timeout.
pub const DEFAULT_FRAME_TIMEOUT: Duration = Duration::from_secs(60);

/// Convert a raw SSE byte stream into a stream of `SseFrame`s.
///
/// Strips the `data: ` prefix, joins multi-line `data` payloads with
/// newlines (per the SSE spec), and terminates on the first blank line
/// that follows a complete event.
///
/// This is intentionally a **stateless** parser: it only emits one frame
/// per call to `parse_chunk`. A real production parser would buffer across
/// chunks, but for our use case the OpenAI server flushes whole events at
/// once, and a small per-chunk buffer in the caller is enough.
pub fn parse_sse_chunk(buf: &str) -> Vec<SseFrame> {
    let mut out = Vec::new();
    let mut event: Option<String> = None;
    let mut data_lines: Vec<String> = Vec::new();
    let mut id: Option<String> = None;
    let mut has_event = false;

    let flush = |event: &mut Option<String>, data: &mut Vec<String>, id: &mut Option<String>, out: &mut Vec<SseFrame>, has_event: &mut bool| {
        if data.is_empty() && !*has_event {
            return;
        }
        let data = data.drain(..).collect::<Vec<_>>().join("\n");
        out.push(SseFrame {
            event: event.take(),
            data,
            id: id.take(),
        });
        *has_event = false;
    };

    for raw_line in buf.split('\n') {
        let line = raw_line.trim_end_matches('\r');
        if line.is_empty() {
            flush(&mut event, &mut data_lines, &mut id, &mut out, &mut has_event);
            continue;
        }
        if let Some(rest) = line.strip_prefix("data:") {
            has_event = true;
            data_lines.push(rest.trim_start().to_string());
        } else if let Some(rest) = line.strip_prefix("event:") {
            has_event = true;
            event = Some(rest.trim().to_string());
        } else if let Some(rest) = line.strip_prefix("id:") {
            id = Some(rest.trim().to_string());
        }
        // Comments (`:` prefix) and unknown fields are ignored.
    }

    // Tail of buffer (no trailing blank line yet) — emit a partial frame so
    // the caller can concatenate with the next chunk.
    if !data_lines.is_empty() || has_event {
        let data = data_lines.join("\n");
        out.push(SseFrame {
            event: event.take(),
            data,
            id: id.take(),
        });
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_event() {
        let frames = parse_sse_chunk("data: hello\n\n");
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].data, "hello");
        assert!(frames[0].event.is_none());
    }

    #[test]
    fn multiple_events() {
        let frames = parse_sse_chunk("data: a\n\ndata: b\n\n");
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[0].data, "a");
        assert_eq!(frames[1].data, "b");
    }

    #[test]
    fn multi_line_data_joined_with_newline() {
        let frames = parse_sse_chunk("data: line1\ndata: line2\n\n");
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].data, "line1\nline2");
    }

    #[test]
    fn event_and_id_fields() {
        let frames = parse_sse_chunk("event: ping\nid: 42\ndata: hi\n\n");
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].event.as_deref(), Some("ping"));
        assert_eq!(frames[0].id.as_deref(), Some("42"));
        assert_eq!(frames[0].data, "hi");
    }

    #[test]
    fn tail_partial_emitted() {
        // No trailing blank line — parser should still emit the partial frame.
        let frames = parse_sse_chunk("data: partial");
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].data, "partial");
    }

    #[test]
    fn ignores_comments() {
        let frames = parse_sse_chunk(": keep-alive\n\ndata: x\n\n");
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].data, "x");
    }
}
```

- [ ] **Step 3:** Run `cargo test --features agent-module --lib engine::kernel::agent_core::transport::tests` — 6 tests must pass

---

## Task 2.4: OpenAIChat protocol — request body

**Files:**
- Create: `src/engine/modules/openai_backend/protocol.rs`
- Create: `src/engine/modules/openai_backend/mod.rs` (declares submodules)

The body schema is the canonical OpenAI Chat Completions shape. Tool calls use the `tools: [{type: "function", function: {name, description, parameters}}]` array.

- [ ] **Step 1:** Create `mod.rs` with:

```rust
//! OpenAI-compatible HTTP LLM backend (Plan 2).
//!
//! Implements the `LlmBackend` trait on top of the OpenAI `/v1/chat/completions`
//! HTTP+SSE protocol. Covers OpenAI, DeepSeek, TogetherAI, Cerebras, and any
//! other OpenAI-compatible deployment.
//!
//! Architecture mirrors OpenNoval's four-axis decomposition:
//!   - `protocol` — request body + stream state machine
//!   - `endpoint` — `baseURL` + `path` (configurable)
//!   - `auth`     — Bearer token
//!   - `framing`  — SSE (provided by `kernel::agent_core::transport`)

pub mod protocol;
pub mod endpoint;
pub mod auth;
pub mod backend;
pub mod retry;
```

(Submodule files come in Tasks 2.5–2.8.)

- [ ] **Step 2:** Create `protocol.rs` with the **body only** (stream parser in Task 2.5):

```rust
//! OpenAI Chat Completions protocol — request body + types.

use serde::{Deserialize, Serialize};

use gearx::engine::kernel::agent_core::backend::{LlmRequest, Message};

/// The shape of the request body POSTed to `/v1/chat/completions`.
#[derive(Debug, Clone, Serialize)]
pub struct OpenAIChatBody<'a> {
    pub model: &'a str,
    pub messages: Vec<OpenAIChatMessage<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tools: Option<Vec<OpenAIChatTool<'a>>>,
    pub stream: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "role", rename_all = "lowercase")]
pub enum OpenAIChatMessage<'a> {
    System { content: &'a str },
    User { content: &'a str },
    Assistant {
        content: Option<&'a str>,
        #[serde(skip_serializing_if = "Option::is_none")]
        tool_calls: Option<Vec<OpenAIChatAssistantToolCallRef<'a>>>,
    },
    Tool {
        tool_call_id: &'a str,
        content: &'a str,
    },
}

/// Reference form of an assistant tool call, used when re-sending history.
/// We use a reference (&'a str) so the body builder can borrow from the
/// `LlmRequest` directly.
#[derive(Debug, Clone, Serialize)]
pub struct OpenAIChatAssistantToolCallRef<'a> {
    pub id: &'a str,
    #[serde(rename = "type")]
    pub kind: &'static str,
    pub function: OpenAIChatFunctionRef<'a>,
}

#[derive(Debug, Clone, Serialize)]
pub struct OpenAIChatFunctionRef<'a> {
    pub name: &'a str,
    pub arguments: &'a str,
}

#[derive(Debug, Clone, Serialize)]
pub struct OpenAIChatTool<'a> {
    #[serde(rename = "type")]
    pub kind: &'static str,
    pub function: OpenAIChatToolFunction<'a>,
}

#[derive(Debug, Clone, Serialize)]
pub struct OpenAIChatToolFunction<'a> {
    pub name: &'a str,
    pub description: &'a str,
    pub parameters: &'a serde_json::Value,
}

impl<'a> OpenAIChatBody<'a> {
    /// Build an OpenAI Chat body from the kernel-level `LlmRequest`.
    pub fn from_request(req: &'a LlmRequest, tools_json: &'a [serde_json::Value]) -> Self {
        let messages = req
            .messages
            .iter()
            .map(message_to_openai)
            .collect();
        let tools = if tools_json.is_empty() {
            None
        } else {
            Some(
                tools_json
                    .iter()
                    .map(|t| OpenAIChatTool {
                        kind: "function",
                        function: OpenAIChatToolFunction {
                            name: t.get("name").and_then(|v| v.as_str()).unwrap_or(""),
                            description: t
                                .get("description")
                                .and_then(|v| v.as_str())
                                .unwrap_or(""),
                            parameters: t.get("parameters").unwrap_or(&serde_json::json!({})),
                        },
                    })
                    .collect(),
            )
        };
        OpenAIChatBody {
            model: &req.model,
            messages,
            tools,
            stream: true,
            temperature: None,
            max_tokens: None,
        }
    }
}

fn message_to_openai(m: &'a Message) -> OpenAIChatMessage<'a> {
    match m.role.as_str() {
        "system" => OpenAIChatMessage::System { content: &m.content },
        "user" => OpenAIChatMessage::User { content: &m.content },
        "assistant" => OpenAIChatMessage::Assistant {
            content: Some(&m.content),
            tool_calls: None, // v0.1: history replay of past tool_calls is a Plan 3 concern
        },
        "tool" => OpenAIChatMessage::Tool {
            // OpenAI expects a tool_call_id; our Message doesn't carry one yet,
            // so we emit an empty id. Plan 3 will thread a typed ToolMessage.
            tool_call_id: "",
            content: &m.content,
        },
        other => OpenAIChatMessage::User { content: &m.content }, // best-effort fallback
        let _ = other; // silence unused warning
    }
}
```

> Note: the `let _ = other;` line keeps the pattern exhaustive without warning; remove if you prefer `#[allow(unreachable_patterns)]` on the function.

- [ ] **Step 3:** Run `cargo build --features agent-openai` — must succeed

---

## Task 2.5: OpenAIChat protocol — SSE stream parser

**Files:**
- Modify: `src/engine/modules/openai_backend/protocol.rs`

Add `OpenAIChatChunk` (one decoded SSE event) and a streaming accumulator that produces the final `LlmResponse`.

- [ ] **Step 1:** Append to `protocol.rs`:

```rust
use gearx::engine::kernel::agent_core::backend::{LlmResponse, ToolCall};

/// One decoded chunk of the OpenAI SSE stream.
#[derive(Debug, Clone, Deserialize)]
pub struct OpenAIChatChunk {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub model: String,
    pub choices: Vec<OpenAIChatChunkChoice>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct OpenAIChatChunkChoice {
    pub index: u32,
    pub delta: OpenAIChatChunkDelta,
    #[serde(default)]
    pub finish_reason: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct OpenAIChatChunkDelta {
    #[serde(default)]
    pub role: Option<String>,
    #[serde(default)]
    pub content: Option<String>,
    #[serde(default)]
    pub tool_calls: Option<Vec<OpenAIChatChunkToolCall>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct OpenAIChatChunkToolCall {
    #[serde(default)]
    pub index: u32,
    #[serde(default)]
    pub id: Option<String>,
    #[serde(rename = "type", default)]
    pub kind: Option<String>,
    pub function: OpenAIChatChunkFunction,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct OpenAIChatChunkFunction {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub arguments: Option<String>,
}

/// Stateful accumulator that turns a sequence of `OpenAIChatChunk`s into one
/// final `LlmResponse`. Mirrors the parser-state pattern in OpenNoval's
/// `protocols/openai-chat.ts`.
#[derive(Debug, Default)]
pub struct OpenAIChatAccumulator {
    pub content: String,
    pub tool_calls: Vec<OpenAIChatAccumulatedToolCall>,
    pub finish_reason: Option<String>,
}

#[derive(Debug, Default, Clone)]
pub struct OpenAIChatAccumulatedToolCall {
    pub index: u32,
    pub id: String,
    pub name: String,
    pub arguments: String,
}

impl OpenAIChatAccumulator {
    pub fn new() -> Self { Self::default() }

    /// Apply a single chunk. Returns the final `LlmResponse` if this chunk
    /// carried a `finish_reason` (and therefore the stream is done).
    pub fn apply(&mut self, chunk: OpenAIChatChunk) -> Option<LlmResponse> {
        for c in chunk.choices {
            if let Some(text) = c.delta.content {
                self.content.push_str(&text);
            }
            if let Some(tcs) = c.delta.tool_calls {
                for tc in tcs {
                    let idx = tc.index as usize;
                    if idx >= self.tool_calls.len() {
                        self.tool_calls.resize(idx + 1, OpenAIChatAccumulatedToolCall::default());
                    }
                    let slot = &mut self.tool_calls[idx];
                    if let Some(id) = tc.id { slot.id = id; }
                    if let Some(name) = tc.function.name { slot.name = name; }
                    if let Some(args) = tc.function.arguments { slot.arguments.push_str(&args); }
                }
            }
            if c.finish_reason.is_some() {
                self.finish_reason = c.finish_reason;
            }
        }
        if self.finish_reason.is_some() { Some(self.finish()) } else { None }
    }

    pub fn finish(&self) -> LlmResponse {
        let tool_calls = self
            .tool_calls
            .iter()
            .filter(|t| !t.name.is_empty())
            .map(|t| ToolCall {
                name: t.name.clone(),
                args: serde_json::from_str(&t.arguments).unwrap_or(serde_json::Value::String(t.arguments.clone())),
            })
            .collect();
        LlmResponse {
            content: self.content.clone(),
            tool_calls,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn chunk(json: serde_json::Value) -> OpenAIChatChunk {
        serde_json::from_value(json).expect("chunk parses")
    }

    #[test]
    fn single_text_chunk_finishes() {
        let mut acc = OpenAIChatAccumulator::new();
        let c = chunk(json!({
            "id": "cmpl-1",
            "model": "gpt",
            "choices": [{
                "index": 0,
                "delta": { "content": "hi" },
                "finish_reason": "stop"
            }]
        }));
        let res = acc.apply(c).expect("finish");
        assert_eq!(res.content, "hi");
        assert!(res.tool_calls.is_empty());
    }

    #[test]
    fn streamed_text_concatenates() {
        let mut acc = OpenAIChatAccumulator::new();
        for piece in ["Hel", "lo", " world"] {
            let c = chunk(json!({
                "choices": [{ "index": 0, "delta": { "content": piece } }]
            }));
            assert!(acc.apply(c).is_none());
        }
        let c = chunk(json!({
            "choices": [{ "index": 0, "delta": {}, "finish_reason": "stop" }]
        }));
        let res = acc.apply(c).unwrap();
        assert_eq!(res.content, "Hello world");
    }

    #[test]
    fn streamed_tool_call_accumulates_arguments() {
        let mut acc = OpenAIChatAccumulator::new();
        // First chunk announces the tool.
        let c1 = chunk(json!({
            "choices": [{
                "index": 0,
                "delta": {
                    "tool_calls": [{
                        "index": 0,
                        "id": "call_1",
                        "type": "function",
                        "function": { "name": "echo", "arguments": "" }
                    }]
                }
            }]
        }));
        assert!(acc.apply(c1).is_none());
        // Subsequent chunks append to arguments.
        for frag in [r#"{"m"#, r#"essag"#, r#"e":"hi"}"#] {
            let c = chunk(json!({
                "choices": [{
                    "index": 0,
                    "delta": {
                        "tool_calls": [{
                            "index": 0,
                            "function": { "arguments": frag }
                        }]
                    }
                }]
            }));
            assert!(acc.apply(c).is_none());
        }
        let c = chunk(json!({
            "choices": [{ "index": 0, "delta": {}, "finish_reason": "tool_calls" }]
        }));
        let res = acc.apply(c).unwrap();
        assert_eq!(res.tool_calls.len(), 1);
        assert_eq!(res.tool_calls[0].name, "echo");
        assert_eq!(res.tool_calls[0].args, json!({"message": "hi"}));
    }

    #[test]
    fn no_finish_yet_returns_none() {
        let mut acc = OpenAIChatAccumulator::new();
        let c = chunk(json!({
            "choices": [{ "index": 0, "delta": { "content": "abc" } }]
        }));
        assert!(acc.apply(c).is_none());
    }
}
```

- [ ] **Step 2:** Run `cargo test --features agent-openai --lib engine::modules::openai_backend::protocol::tests` — 4 tests must pass

---

## Task 2.6: OpenAIEndpoint + OpenAIAuth

**Files:**
- Create: `src/engine/modules/openai_backend/endpoint.rs`
- Create: `src/engine/modules/openai_backend/auth.rs`

- [ ] **Step 1:** Create `endpoint.rs`:

```rust
//! Endpoint configuration for OpenAI-compatible backends.

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenAIEndpoint {
    pub base_url: String,
    pub path: String,
}

impl OpenAIEndpoint {
    pub const DEFAULT_BASE_URL: &'static str = "https://api.openai.com/v1";
    pub const DEFAULT_PATH: &'static str = "/chat/completions";

    pub fn new(base_url: impl Into<String>, path: impl Into<String>) -> Self {
        Self { base_url: base_url.into(), path: path.into() }
    }

    pub fn openai_default() -> Self {
        Self::new(Self::DEFAULT_BASE_URL, Self::DEFAULT_PATH)
    }

    /// Render the full URL. Caller passes the path; we glue it onto the base.
    pub fn url(&self) -> String {
        let base = self.base_url.trim_end_matches('/');
        let path = self.path.trim_start_matches('/');
        format!("{}/{}", base, path)
    }

    /// Convenience for OpenAI-compatible deployments (DeepSeek, TogetherAI, …).
    pub fn openai_compatible(base_url: impl Into<String>) -> Self {
        Self::new(base_url, Self::DEFAULT_PATH)
    }
}

impl Default for OpenAIEndpoint {
    fn default() -> Self { Self::openai_default() }
}

impl fmt::Display for OpenAIEndpoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.url())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_url() {
        let e = OpenAIEndpoint::openai_default();
        assert_eq!(e.url(), "https://api.openai.com/v1/chat/completions");
    }

    #[test]
    fn strips_trailing_slash() {
        let e = OpenAIEndpoint::new("https://api.deepseek.com/v1/", "/chat/completions");
        assert_eq!(e.url(), "https://api.deepseek.com/v1/chat/completions");
    }

    #[test]
    fn openai_compatible_helper() {
        let e = OpenAIEndpoint::openai_compatible("https://api.together.xyz/v1");
        assert_eq!(e.url(), "https://api.together.xyz/v1/chat/completions");
    }
}
```

- [ ] **Step 2:** Create `auth.rs`:

```rust
//! Bearer-token authentication for OpenAI-compatible backends.
//!
//! Resolution order (mirrors OpenNoval's `AuthOptions.bearer`):
//!   1. explicit `key` argument
//!   2. `OPENAI_API_KEY` env var
//!
//! Returns an `Auth` value that can stamp `Authorization: Bearer …` onto
//! outgoing requests. The key is held in a `String` for simplicity; if
//! memory-zeroization becomes a concern, swap for `secrecy::Secret<String>`.

use std::env;

use crate::engine::kernel::agent_core::error::LlmError;

#[derive(Debug, Clone)]
pub struct OpenAIAuth {
    pub key: String,
}

impl OpenAIAuth {
    pub fn new(key: impl Into<String>) -> Self { Self { key: key.into() } }

    /// Build auth from an explicit key, falling back to `OPENAI_API_KEY`.
    pub fn from_env_or(key: Option<String>) -> Result<Self, LlmError> {
        if let Some(k) = key {
            if !k.is_empty() { return Ok(Self::new(k)); }
        }
        match env::var("OPENAI_API_KEY") {
            Ok(k) if !k.is_empty() => Ok(Self::new(k)),
            _ => Err(LlmError::Auth(
                "OpenAI API key not provided (pass api_key or set OPENAI_API_KEY)".into(),
            )),
        }
    }

    pub fn header_value(&self) -> String { format!("Bearer {}", self.key) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_key_wins() {
        let a = OpenAIAuth::from_env_or(Some("explicit".into())).unwrap();
        assert_eq!(a.key, "explicit");
    }

    #[test]
    fn empty_explicit_falls_back_to_env() {
        // Set the env var temporarily for the test.
        // SAFETY: test-only single-thread access pattern.
        unsafe { env::set_var("OPENAI_API_KEY", "from-env"); }
        let a = OpenAIAuth::from_env_or(Some(String::new())).unwrap();
        unsafe { env::remove_var("OPENAI_API_KEY"); }
        assert_eq!(a.key, "from-env");
    }

    #[test]
    fn missing_key_errors() {
        unsafe { env::remove_var("OPENAI_API_KEY"); }
        let r = OpenAIAuth::from_env_or(None);
        assert!(matches!(r, Err(LlmError::Auth(_))));
    }

    #[test]
    fn header_format() {
        let a = OpenAIAuth::new("sk-abc");
        assert_eq!(a.header_value(), "Bearer sk-abc");
    }
}
```

- [ ] **Step 3:** Run `cargo test --features agent-openai --lib engine::modules::openai_backend::endpoint::tests engine::modules::openai_backend::auth::tests` — 7 tests must pass

---

## Task 2.7: OpenAIBackend — assemble four axes + impl LlmBackend

**Files:**
- Create: `src/engine/modules/openai_backend/backend.rs`

- [ ] **Step 1:** Create `backend.rs`:

```rust
//! `OpenAIBackend`: real `LlmBackend` over HTTP+SSE.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use bytes::Bytes;
use futures::StreamExt;
use reqwest::Client;

use crate::engine::kernel::agent_core::backend::{LlmBackend, LlmRequest, LlmResponse, Message, ToolCall};
use crate::engine::kernel::agent_core::error::LlmError;

use super::auth::OpenAIAuth;
use super::endpoint::OpenAIEndpoint;
use super::protocol::{OpenAIChatAccumulator, OpenAIChatBody, OpenAIChatChunk};
use super::retry::with_retry;

pub struct OpenAIBackend {
    pub endpoint: OpenAIEndpoint,
    pub auth: OpenAIAuth,
    pub client: Client,
}

impl OpenAIBackend {
    pub fn new(endpoint: OpenAIEndpoint, auth: OpenAIAuth) -> Self {
        let client = Client::builder()
            .timeout(Duration::from_secs(120))
            .build()
            .expect("reqwest client builds");
        Self { endpoint, auth, client }
    }

    pub fn from_env(endpoint: OpenAIEndpoint) -> Result<Self, LlmError> {
        let auth = OpenAIAuth::from_env_or(None)?;
        Ok(Self::new(endpoint, auth))
    }
}

#[async_trait]
impl LlmBackend for OpenAIBackend {
    fn name(&self) -> &str { "openai" }

    async fn complete(&self, req: LlmRequest) -> Result<LlmResponse, LlmError> {
        // Convert ToolDefinitions (from LlmRequest.tools) to JSON values for the body.
        let tools_json: Vec<serde_json::Value> = req
            .tools
            .iter()
            .map(|t| serde_json::json!({
                "name": t.name,
                "description": t.description,
                "parameters": t.parameters,
            }))
            .collect();

        let body = OpenAIChatBody::from_request(&req, &tools_json);
        let url = self.endpoint.url();
        let header = self.auth.header_value();

        // Retry on 429/5xx. Each attempt builds a fresh request body.
        let response = with_retry(3, Duration::from_millis(500), || async {
            let res = self
                .client
                .post(&url)
                .header("Authorization", &header)
                .header("Content-Type", "application/json")
                .json(&body)
                .send()
                .await
                .map_err(|e| LlmError::Network(e.to_string()))?;
            let status = res.status();
            if status.as_u16() == 429 {
                // Try to parse Retry-After; fall back to the default.
                let retry_after = res
                    .headers()
                    .get("Retry-After")
                    .and_then(|h| h.to_str().ok())
                    .and_then(|s| s.parse::<u64>().ok())
                    .map(Duration::from_secs)
                    .unwrap_or(Duration::from_secs(1));
                return Err(LlmError::RateLimited { retry_after });
            }
            if status.is_server_error() {
                return Err(LlmError::Server(format!("HTTP {status}")));
            }
            if !status.is_success() {
                let body = res.text().await.unwrap_or_default();
                if status.as_u16() == 401 || status.as_u16() == 403 {
                    return Err(LlmError::Auth(format!("HTTP {status}: {body}")));
                }
                return Err(LlmError::InvalidRequest(format!("HTTP {status}: {body}")));
            }
            Ok(res)
        })
        .await?;

        // Stream the response body chunk by chunk.
        let mut stream = response.bytes_stream();
        let mut acc = OpenAIChatAccumulator::new();
        let mut buffer = String::new();

        while let Some(item) = stream.next().await {
            let chunk: Bytes = item.map_err(|e| LlmError::Network(e.to_string()))?;
            buffer.push_str(&String::from_utf8_lossy(&chunk));
            // Split on the SSE event separator (blank line) and parse each
            // complete event. The last (possibly partial) event stays in
            // the buffer for the next iteration.
            let mut start = 0usize;
            while let Some(end) = buffer[start..].find("\n\n").map(|o| start + o) {
                let event = &buffer[start..end];
                start = end + 2;
                for line in event.lines() {
                    if let Some(rest) = line.strip_prefix("data:") {
                        let data = rest.trim();
                        if data == "[DONE]" { return Ok(acc.finish()); }
                        if data.is_empty() { continue; }
                        let chunk: OpenAIChatChunk = serde_json::from_str(data)
                            .map_err(|e| LlmError::InvalidProviderOutput(format!("SSE JSON: {e}; data={data}")))?;
                        if let Some(resp) = acc.apply(chunk) { return Ok(resp); }
                    }
                }
            }
            buffer = buffer.split_off(start);
        }
        // Stream ended without a [DONE] sentinel — return what we have.
        Ok(acc.finish())
    }
}

/// Helper: build a `LlmRequest` with one user message (used in tests).
pub fn single_user_request(model: impl Into<String>, content: impl Into<String>) -> LlmRequest {
    LlmRequest {
        model: model.into(),
        messages: vec![Message { role: "user".into(), content: content.into() }],
        tools: vec![],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::kernel::agent_core::backend::ToolDefinition;
    use serde_json::json;
    use std::sync::Arc;

    /// A non-network round-trip: assert the body builder sees the right
    /// messages/tools, and that `accumulator` is consistent.
    #[test]
    fn body_serializes_with_user_message() {
        let req = single_user_request("gpt-4o-mini", "hi");
        let tools = vec![json!({ "name": "echo", "description": "echo", "parameters": { "type": "object" } })];
        let body = OpenAIChatBody::from_request(&req, &tools);
        let s = serde_json::to_value(&body).unwrap();
        assert_eq!(s["model"], "gpt-4o-mini");
        assert_eq!(s["stream"], true);
        assert_eq!(s["messages"][0]["role"], "user");
        assert_eq!(s["messages"][0]["content"], "hi");
        assert_eq!(s["tools"][0]["type"], "function");
        assert_eq!(s["tools"][0]["function"]["name"], "echo");
    }

    /// Construction never panics, even without env vars.
    #[test]
    fn openai_backend_construction() {
        let ep = OpenAIEndpoint::openai_default();
        let auth = OpenAIAuth::new("sk-test");
        let b = OpenAIBackend::new(ep, auth);
        assert_eq!(b.name(), "openai");
    }
}
```

- [ ] **Step 2:** Run `cargo test --features agent-openai --lib engine::modules::openai_backend::backend::tests` — 2 tests must pass
- [ ] **Step 3:** Run `cargo build --features agent-openai` — must succeed

---

## Task 2.8: Retry policy

**Files:**
- Create: `src/engine/modules/openai_backend/retry.rs`

- [ ] **Step 1:** Create `retry.rs`:

```rust
//! Exponential-backoff retry for HTTP LLM calls.

use std::future::Future;
use std::time::Duration;

use crate::engine::kernel::agent_core::error::LlmError;

/// Run `op` up to `max_attempts` times, doubling the delay after each
/// retryable failure. Stops early on success or non-retryable error.
pub async fn with_retry<T, F, Fut>(
    max_attempts: u32,
    initial_backoff: Duration,
    mut op: F,
) -> Result<T, LlmError>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<T, LlmError>>,
{
    let mut backoff = initial_backoff;
    for attempt in 1..=max_attempts {
        match op().await {
            Ok(v) => return Ok(v),
            Err(e) => {
                if !is_retryable(&e) || attempt == max_attempts {
                    return Err(e);
                }
                tokio::time::sleep(backoff).await;
                backoff = (backoff * 2).min(Duration::from_secs(30));
            }
        }
    }
    unreachable!("loop exits with Ok or Err")
}

fn is_retryable(e: &LlmError) -> bool {
    matches!(e,
        LlmError::RateLimited { .. } |
        LlmError::Server(_) |
        LlmError::Network(_)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    #[tokio::test]
    async fn retries_on_rate_limited_then_succeeds() {
        let calls = AtomicU32::new(0);
        let result: Result<&'static str, LlmError> = with_retry(3, Duration::from_millis(1), || async {
            let n = calls.fetch_add(1, Ordering::SeqCst);
            if n < 1 {
                Err(LlmError::RateLimited { retry_after: Duration::from_millis(1) })
            } else {
                Ok("ok")
            }
        }).await;
        assert_eq!(result.unwrap(), "ok");
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn does_not_retry_on_auth() {
        let calls = AtomicU32::new(0);
        let result: Result<&'static str, LlmError> = with_retry(3, Duration::from_millis(1), || async {
            calls.fetch_add(1, Ordering::SeqCst);
            Err(LlmError::Auth("nope".into()))
        }).await;
        assert!(matches!(result, Err(LlmError::Auth(_))));
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn gives_up_after_max_attempts() {
        let calls = AtomicU32::new(0);
        let result: Result<&'static str, LlmError> = with_retry(3, Duration::from_millis(1), || async {
            calls.fetch_add(1, Ordering::SeqCst);
            Err(LlmError::Server("boom".into()))
        }).await;
        assert!(matches!(result, Err(LlmError::Server(_))));
        assert_eq!(calls.load(Ordering::SeqCst), 3);
    }
}
```

- [ ] **Step 2:** Run `cargo test --features agent-openai --lib engine::modules::openai_backend::retry::tests` — 3 tests must pass

---

## Task 2.9: Module registration

**Files:**
- Modify: `src/engine/modules/openai_backend/mod.rs`
- Modify: `src/engine/modules/mod.rs`

- [ ] **Step 1:** Append to `openai_backend/mod.rs`:

```rust
use std::sync::OnceLock;
use smallvec::SmallVec;
use semver::Version;

use crate::engine::kernel::module::{HostEnv, Module, ModuleError, ModuleId, ModuleManifest};

pub const MODULE_ID: &str = "openai_backend";

pub struct OpenAIBackendModule;

impl Module for OpenAIBackendModule {
    fn manifest(&self) -> &ModuleManifest {
        static M: OnceLock<ModuleManifest> = OnceLock::new();
        M.get_or_init(|| ModuleManifest {
            id: ModuleId::new(MODULE_ID),
            version: Version::new(0, 1, 0),
            tools: SmallVec::new(),
            permissions: SmallVec::new(),
            depends_on: SmallVec::new(),
        })
    }
    fn install(&self, _env: &mut HostEnv<'_>) -> Result<(), ModuleError> {
        tracing::info!(module = MODULE_ID, "OpenAIBackendModule installed");
        Ok(())
    }
    fn uninstall(&self, _env: &mut HostEnv<'_>) -> Result<(), ModuleError> {
        tracing::info!(module = MODULE_ID, "OpenAIBackendModule uninstalled");
        Ok(())
    }
}
```

- [ ] **Step 2:** Add `#[cfg(feature = "agent-openai")] pub mod openai_backend;` to `src/engine/modules/mod.rs` (after the existing `pub mod agent_runtime;` line)

- [ ] **Step 3:** Run `cargo build --features agent-openai` — must succeed
- [ ] **Step 4:** Run `cargo test --features agent-openai --lib` — all kernel + openai_backend tests must pass

---

## Task 2.10: Demo wiring — gated real backend

**Files:**
- Modify: `src/demo/mod.rs`
- Create: `src/demo/real_agent_loop.rs` (gated by `agent-openai`)

- [ ] **Step 1:** Create `real_agent_loop.rs` (only compiled under the feature):

```rust
//! Optional real-backend Agent loop. Activated by `agent-openai` feature
//! AND the presence of `OPENAI_API_KEY`. Falls back silently to mock when
//! either is missing so the demo binary never crashes on dev machines.

#![cfg(feature = "agent-openai")]

use std::sync::Arc;

use bevy_ecs::prelude::*;
use bevy_ecs::schedule::Schedule;
use pollster::block_on;

use gearx::engine::kernel::agent_core::backend::ToolCall;
use gearx::engine::kernel::agent_core::tool::ToolContext;
use gearx::engine::kernel::agent_core::{LlmBackend, LlmRequest, Message, Tool};

use gearx::engine::modules::openai_backend::auth::OpenAIAuth;
use gearx::engine::modules::openai_backend::backend::OpenAIBackend;
use gearx::engine::modules::openai_backend::endpoint::OpenAIEndpoint;

use crate::demo::echo_tool::{EchoArgs, EchoTool};
use crate::demo::agent_loop::AgentLoopReport;

pub fn run_if_configured(n_cycles: u32) -> Option<AgentLoopReport> {
    let auth = OpenAIAuth::from_env_or(None).ok()?;
    let backend = OpenAIBackend::new(OpenAIEndpoint::openai_default(), auth);
    let backend: Arc<dyn LlmBackend> = Arc::new(backend);

    let mut world = World::new();
    let mut schedule = Schedule::default();

    let bundle = crate::demo::agent_loop::build_demo_bundle();
    world.spawn(bundle);

    let mut invocations: u32 = 0;
    for cycle in 0..n_cycles {
        let mut should_decide = false;
        {
            let mut q = world.query::<(&crate::demo::agent_loop::AgentStateShim, &mut crate::demo::agent_loop::TriggerShim)>();
            for (state, mut trigger) in q.iter_mut(&mut world) {
                if state.is_disabled() { continue; }
                let now = std::time::Instant::now();
                if trigger.should_fire(now) {
                    should_decide = true;
                    trigger.mark_decided(now);
                }
            }
        }
        if should_decide {
            let req = LlmRequest {
                model: std::env::var("OPENAI_MODEL").unwrap_or_else(|_| "gpt-4o-mini".into()),
                messages: vec![Message { role: "user".into(), content: format!("cycle {cycle}: please call the echo tool") }],
                tools: vec![],
            };
            let resp = block_on(backend.complete(req)).ok()?;
            for call in resp.tool_calls {
                if call.name == "echo" {
                    let args: EchoArgs = serde_json::from_value(call.args).ok()?;
                    let out = <EchoTool as Tool>::invoke(&EchoTool, &ToolContext::default(), args).ok()?;
                    tracing::info!(target: "gearx::demo::agent", "cycle={} echoed={}", cycle, out.echoed);
                    invocations += 1;
                }
            }
        }
        schedule.run(&mut world);
    }
    Some(AgentLoopReport { cycles: n_cycles, tool_invocations: invocations })
}
```

> **Note on the shim types**: the demo currently keeps `AgentState` and `DecisionTrigger` in the private `agent_loop` module. To avoid leaking them, expose small newtype shims OR (preferred) make `run` itself a method on the existing `agent_loop` module. Use the second approach if you can refactor — see Step 2.

- [ ] **Step 2:** In `src/demo/agent_loop.rs`, expose two helpers (so `real_agent_loop` doesn't need to know the types):

```rust
// At the top of agent_loop.rs, after the imports:
pub use gearx::engine::modules::agent_runtime::{AgentState, DecisionTrigger};

/// Public hook: build the same demo `AgentBundle` the mock loop uses.
pub fn build_demo_bundle() -> crate::demo::agent_loop::AgentBundle {
    AgentBundle::new(
        AgentId::new("demo.guide"),
        Persona::new("Guide")
            .with_backstory("A real-LLM test NPC.")
            .with_system_prompt("When asked, call the `echo` tool."),
    )
    .with_trigger(DecisionTrigger::default()
        .with_interval(std::time::Duration::from_millis(50))
        .with_event_cooldown(std::time::Duration::from_millis(20))
        .on(EventKind::PlayerSpoken))
}
```

Then rewrite `real_agent_loop.rs` to use `build_demo_bundle()` and to query `(&AgentState, &mut DecisionTrigger)` directly.

- [ ] **Step 3:** In `src/demo/mod.rs`, after the existing `agent_loop::run(6)`, append:

```rust
#[cfg(feature = "agent-openai")]
{
    if let Some(report) = real_agent_loop::run_if_configured(3) {
        println!(
            "[real-agent-demo] cycles={} tool_invocations={}",
            report.cycles, report.tool_invocations
        );
    } else {
        println!("[real-agent-demo] OPENAI_API_KEY not set; skipped real backend");
    }
}
```

And add `#[cfg(feature = "agent-openai")] mod real_agent_loop;` near the other `mod` declarations.

- [ ] **Step 4:** Run `cargo build --features agent-openai` — must succeed
- [ ] **Step 5:** Run `cargo test --features agent-openai` — 41 + 16 = 57 tests must pass (rough count; the new ones are in transport + openai_backend)

---

## Self-Review

### Spec Coverage

| Spec Section | Task |
|--------------|------|
| §4.1 Tool (unchanged) | Plan 1 |
| §4.2 LlmBackend trait | Task 2.7 (impl on `OpenAIBackend`) |
| §4.7 DecisionTicket (async LLM) | already async in Plan 1; Plan 2 keeps it async via `async_trait` |
| Plan 2 env-var key resolution | Task 2.6 (Auth::from_env_or) |
| Plan 2 retry policy | Task 2.8 |

### Type Consistency Check

- `LlmResponse.tool_calls: Vec<ToolCall>` — Plan 1 used it; Plan 2 also produces it via `OpenAIChatAccumulator::finish`. ✓
- `LlmRequest.tools: Vec<ToolDefinition>` — Plan 1 left empty; Plan 2 reads it in `OpenAIBackend::complete` and converts to body JSON. ✓
- `LlmError` variants added in Task 2.2 are referenced by all later tasks. ✓
- `Message.role: String` — Plan 2's `message_to_openai` matches on it. ✓

### Placeholder Scan

No "TBD" / "implement later" / "similar to" placeholders remain. The real-LLM demo gracefully no-ops without a key.

---

## Done When

- [ ] `cargo build --features agent-openai` succeeds
- [ ] `cargo test --features agent-openai` passes (≥ 55 tests)
- [ ] `cargo clippy --features agent-openai --lib --tests` reports no errors
- [ ] Setting `OPENAI_API_KEY` and running the demo prints `[real-agent-demo] cycles=3 tool_invocations=N` (N depends on the model)

---

## Next Plan

**Plan 3: Anthropic Backend** (`/v1/messages` with `tool_use` blocks, prompt caching) and **Tool history replay** (carry `tool_call_id` through `Message::Tool` so multi-turn tool loops work).
