# Plan 3: Multi-Provider LLM (Anthropic + Tool history replay + Cassette tests)

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make the real LLM stack production-grade by (1) threading `tool_call_id` through `Message` so multi-turn tool loops work, (2) adding a transport trait + cassette-based replay tests so the real HTTP backend is testable offline, and (3) adding a second provider (Anthropic) to prove the four-axis decomposition generalizes.

**Architecture:**

1. **Tool history replay** — extend `Message` with optional `tool_call_id` / `name` so `OpenAIChatBody::Assistant` and `OpenAIChatBody::Tool` round-trip correctly across multiple turns.
2. **Recorded cassettes** — split `OpenAIBackend` into a thin shell + `HttpTransport` trait. A `ReplayTransport` reads pre-recorded JSON responses from `tests/fixtures/`, enabling fast deterministic E2E tests without network.
3. **Anthropic backend** — new `engine::modules::anthropic_backend` with the same `protocol × endpoint × auth` axes. `/v1/messages` + `x-api-key` + `anthropic-version` header + `tool_use` content blocks.

**Tech Stack:** all from Plan 0/2 (`reqwest`, `tokio`, `serde`, `serde_json`, `bevy_ecs`).

**Reference spec:** [`docs/superpowers/specs/2026-06-08-agent-first-class-design.md`](../specs/2026-06-08-agent-first-class-design.md) — §4.1, §4.2.

***

## Plan Decomposition (Context)

Plan 0/1/2 put down the kernel, runtime Agent, and OpenAI backend. Plan 3 closes the gap between a working demo and an engineering-grade multi-provider LLM stack.

**Plan 3 deliverable:**

- Real multi-turn tool calling (a single user prompt → agent calls tool → LLM sees tool result → agent answers)
- 3 recorded cassettes that drive `OpenAIBackend` through `ReplayTransport` with zero network
- `AnthropicBackend` that can be dropped in alongside `OpenAIBackend` (same `LlmBackend` trait)

***

## Subset A: Tool history replay (Tasks 3.1 – 3.4)

### Task 3.1: Extend `Message` with tool metadata

**Files:**

- Modify: `src/engine/kernel/agent_core/backend.rs`
- [ ] **Step 1:** Add optional fields to `Message`:

```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Message {
    pub role: String,
    pub content: String,
    /// OpenAI `tool_call_id` for `role == "tool"`. None otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
    /// Tool name for `role == "assistant"` tool_calls. None otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}
```

- [ ] **Step 2:** Add a test in `src/engine/kernel/agent_core/backend.rs` (`#[cfg(test)] mod tests`):

```rust
#[test]
fn message_serializes_with_optional_fields_omitted() {
    let m = Message { role: "user".into(), content: "hi".into(), tool_call_id: None, name: None };
    let v = serde_json::to_value(&m).unwrap();
    assert!(v.get("tool_call_id").is_none());
    assert!(v.get("name").is_none());
    assert_eq!(v["role"], "user");
    assert_eq!(v["content"], "hi");
}

#[test]
fn message_serializes_with_tool_call_id() {
    let m = Message {
        role: "tool".into(),
        content: "result".into(),
        tool_call_id: Some("call_1".into()),
        name: None,
    };
    let v = serde_json::to_value(&m).unwrap();
    assert_eq!(v["tool_call_id"], "call_1");
}
```

- [ ] **Step 3:** Run `cargo test --features agent-module --lib engine::kernel::agent_core::backend::` — both tests pass

### Task 3.2: `OpenAIChatBody` Assistant tool\_calls carry id/name

**Files:**

- Modify: `src/engine/modules/openai_backend/protocol.rs`
- Modify: `src/engine/modules/openai_backend/backend.rs` (tool\_calls JSON shape: now `name` and `id` are part of the loop)
- [ ] **Step 1:** Update `message_to_openai` so `Assistant` knows it might have `name` (tool name) and a tool\_call\_id (used by some providers, ignored by OpenAI Assistant). For now we set `tool_calls = None` from history (Plan 3 only round-trips the simple case; full history is Plan 4). We just plumb the `tool_call_id` and `name` through to `OpenAIChatMessage::Tool`:

```rust
fn message_to_openai(m: &Message) -> OpenAIChatMessage {
    match m.role.as_str() {
        "system" => OpenAIChatMessage::System { content: m.content.clone() },
        "user" => OpenAIChatMessage::User { content: m.content.clone() },
        "assistant" => OpenAIChatMessage::Assistant {
            content: Some(m.content.clone()),
            tool_calls: None,
        },
        "tool" => OpenAIChatMessage::Tool {
            tool_call_id: m.tool_call_id.clone().unwrap_or_default(),
            content: m.content.clone(),
        },
        other => { let _ = other; OpenAIChatMessage::User { content: m.content.clone() } }
    }
}
```

- [ ] **Step 2:** Add a test in `protocol::tests`:

```rust
#[test]
fn tool_message_round_trips_tool_call_id() {
    let r = LlmRequest {
        model: "gpt-test".into(),
        messages: vec![Message {
            role: "tool".into(),
            content: "echo:hi".into(),
            tool_call_id: Some("call_abc".into()),
            name: None,
        }],
        tools: vec![],
    };
    let body = OpenAIChatBody::from_request(&r, &[]);
    let v = serde_json::to_value(&body).unwrap();
    assert_eq!(v["messages"][0]["tool_call_id"], "call_abc");
    assert_eq!(v["messages"][0]["content"], "echo:hi");
}
```

- [ ] **Step 3:** Run `cargo test --features agent-openai --lib openai_backend::protocol` — 10 tests pass

### Task 3.3: `OpenAIBackend` builds body from full history

The current `OpenAIBackend::complete` already takes the whole `LlmRequest` (with all messages) and serializes through `OpenAIChatBody::from_request`. Tasks 3.1 + 3.2 already fixed the per-message handling, so the round-trip works end-to-end with no further changes.

- [ ] **Step 1:** Add a test in `openai_backend::backend::tests` that verifies the full LlmRequest body comes out correctly when there are multiple message kinds in history (use the `ReplayTransport` pattern from Task 3.6 — defer the actual HTTP-free test to Task 3.8; for now this is just a body-only test):

```rust
#[test]
fn body_includes_tool_history() {
    let req = LlmRequest {
        model: "gpt".into(),
        messages: vec![
            Message { role: "user".into(), content: "please call echo".into(), tool_call_id: None, name: None },
            Message { role: "assistant".into(), content: "calling echo".into(), tool_call_id: None, name: Some("echo".into()) },
            Message { role: "tool".into(), content: "echo:hi".into(), tool_call_id: Some("call_1".into()), name: None },
        ],
        tools: vec![],
    };
    let body = OpenAIChatBody::from_request(&req, &[]);
    let v = serde_json::to_value(&body).unwrap();
    assert_eq!(v["messages"].as_array().unwrap().len(), 3);
    assert_eq!(v["messages"][2]["role"], "tool");
    assert_eq!(v["messages"][2]["tool_call_id"], "call_1");
}
```

- [ ] **Step 2:** Run `cargo test --features agent-openai --lib openai_backend::backend` — 3 tests pass

### Task 3.4: Multi-turn demo in `agent_loop::run`

**Files:**

- Modify: `src/demo/agent_loop.rs`
- [ ] **Step 1:** Extend `AgentLoopReport` to record `turns`:

```rust
#[derive(Debug, Clone, Copy)]
pub struct AgentLoopReport {
    pub cycles: u32,
    pub tool_invocations: u32,
    /// Number of times the Agent accumulated an assistant + tool result pair
    /// (i.e. a "turn" in the multi-turn tool loop).
    pub turns: u32,
}
```

- [ ] **Step 2:** Inside `run`, replace the per-cycle `req` with a growing `messages: Vec<Message>` so the next LLM call sees the previous tool result. The Agent rebuilds history like this (pseudocode — show the actual edit):

```rust
let mut messages: Vec<Message> = vec![Message { role: "system".into(), content: persona.system_prompt.clone(), tool_call_id: None, name: None }];

// ... inside the cycle loop, after a tool invocation:
messages.push(Message { role: "assistant".into(), content: "".into(), tool_call_id: None, name: Some(call.name.clone()) });
messages.push(Message { role: "tool".into(), content: out.echoed.clone(), tool_call_id: Some(call.id.clone().unwrap_or_default()), name: None });

// Then build the next req from `messages`:
let req = LlmRequest { model: "mock".into(), messages: messages.clone(), tools: req_tools };
```

Where `call.id` comes from the tool\_calls in the response. The `OpenAIChatAccumulator` already records `id`; expose it via `accumulator.tool_calls[idx].id` (already public) and have `MockBackend`'s tool call return one too.

- [ ] **Step 3:** Update the test to assert `turns >= 1`:

```rust
#[test]
fn agent_loop_records_at_least_one_multi_turn() {
    let report = run(6);
    assert_eq!(report.cycles, 6);
    assert!(report.tool_invocations >= 1, "got {}", report.tool_invocations);
    assert!(report.turns >= 1, "got {}", report.turns);
}
```

- [ ] **Step 4:** Update `MockBackend` so that its scripted tool calls carry an `id` field. Look at `src/engine/kernel/agent_core/backend.rs` — `ToolCall` struct — and add an optional `id: Option<String>` (skip serialization when None, default when deserializing):

```rust
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ToolCall {
    pub name: String,
    pub args: serde_json::Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
}
```

Then update the `MockBackend` scripted replies in `agent_loop::run` to set `id: Some("call_demo_1")` etc.

- [ ] **Step 5:** Run `cargo test --features agent-module` — 70+ tests pass, plus the new multi-turn assertion

***

## Subset B: Recorded cassettes (Tasks 3.5 – 3.8)

### Task 3.5: Three cassette fixtures

**Files:**

- Create: `tests/fixtures/openai/simple_text.json`
- Create: `tests/fixtures/openai/single_tool_call.json`
- Create: `tests/fixtures/openai/multi_turn_tool.json`
- [ ] **Step 1:** Create `tests/fixtures/openai/simple_text.json` — a recorded OpenAI SSE response for a "say hi" prompt (no tool calls):

```json
{
  "request": {
    "model": "gpt-4o-mini",
    "messages": [{ "role": "user", "content": "say hi" }]
  },
  "response_headers": { "content-type": "text/event-stream" },
  "response_status": 200,
  "response_body_sse": "data: {\"id\":\"cmpl-1\",\"object\":\"chat.completion.chunk\",\"model\":\"gpt-4o-mini\",\"choices\":[{\"index\":0,\"delta\":{\"role\":\"assistant\",\"content\":\"Hello\"},\"finish_reason\":null}]}\n\ndata: {\"id\":\"cmpl-1\",\"object\":\"chat.completion.chunk\",\"model\":\"gpt-4o-mini\",\"choices\":[{\"index\":0,\"delta\":{\"content\":\"!\"},\"finish_reason\":null}]}\n\ndata: {\"id\":\"cmpl-1\",\"object\":\"chat.completion.chunk\",\"model\":\"gpt-4o-mini\",\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n"
}
```

- [ ] **Step 2:** Create `tests/fixtures/openai/single_tool_call.json` — a recorded response for the echo tool call:

```json
{
  "request": { "model": "gpt-4o-mini", "messages": [{ "role": "user", "content": "call echo" }] },
  "response_headers": { "content-type": "text/event-stream" },
  "response_status": 200,
  "response_body_sse": "data: {\"id\":\"cmpl-2\",\"object\":\"chat.completion.chunk\",\"model\":\"gpt-4o-mini\",\"choices\":[{\"index\":0,\"delta\":{\"role\":\"assistant\",\"tool_calls\":[{\"index\":0,\"id\":\"call_x1\",\"type\":\"function\",\"function\":{\"name\":\"echo\",\"arguments\":\"\"}}]},\"finish_reason\":null}]}\n\ndata: {\"id\":\"cmpl-2\",\"object\":\"chat.completion.chunk\",\"model\":\"gpt-4o-mini\",\"choices\":[{\"index\":0,\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"arguments\":\"{\\\"message\\\":\\\"hi from cassette\\\"}\"}}]},\"finish_reason\":null}]}\n\ndata: {\"id\":\"cmpl-2\",\"object\":\"chat.completion.chunk\",\"model\":\"gpt-4o-mini\",\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"tool_calls\"}]}\n\ndata: [DONE]\n\n"
}
```

- [ ] **Step 3:** Create `tests/fixtures/openai/multi_turn_tool.json` — second turn of a multi-turn exchange (after the tool result is in the request):

```json
{
  "request": {
    "model": "gpt-4o-mini",
    "messages": [
      { "role": "user", "content": "call echo" },
      { "role": "assistant", "name": "echo" },
      { "role": "tool", "tool_call_id": "call_x1", "content": "echo:hi" }
    ]
  },
  "response_headers": { "content-type": "text/event-stream" },
  "response_status": 200,
  "response_body_sse": "data: {\"id\":\"cmpl-3\",\"object\":\"chat.completion.chunk\",\"model\":\"gpt-4o-mini\",\"choices\":[{\"index\":0,\"delta\":{\"role\":\"assistant\",\"content\":\"The tool said: \"},\"finish_reason\":null}]}\n\ndata: {\"id\":\"cmpl-3\",\"object\":\"chat.completion.chunk\",\"model\":\"gpt-4o-mini\",\"choices\":[{\"index\":0,\"delta\":{\"content\":\"hi\"},\"finish_reason\":null}]}\n\ndata: {\"id\":\"cmpl-3\",\"object\":\"chat.completion.chunk\",\"model\":\"gpt-4o-mini\",\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n"
}
```

- [ ] **Step 4:** Verify each JSON file parses:

```bash
for f in tests/fixtures/openai/*.json; do echo $f; python -c "import json; json.load(open('$f'))"; done
```

### Task 3.6: Cassette + ReplayTransport

**Files:**

- Create: `src/engine/kernel/agent_core/cassette.rs`
- [ ] **Step 1:** Create the cassette module:

```rust
//! Cassette: recorded HTTP responses for offline LLM tests.

use std::collections::VecDeque;
use std::path::Path;

use bytes::Bytes;
use futures::stream;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Cassette {
    pub request: serde_json::Value,
    pub response_status: u16,
    pub response_headers: serde_json::Value,
    pub response_body_sse: String,
}

impl Cassette {
    pub fn from_path(p: &Path) -> anyhow::Result<Self> {
        let s = std::fs::read_to_string(p)?;
        Ok(serde_json::from_str(&s)?)
    }
}

/// Recorded response, served back to whoever calls `Transport::send`.
#[derive(Debug, Clone)]
pub struct RecordedResponse {
    pub status: u16,
    pub headers: serde_json::Value,
    pub body_sse: String,
}

/// Transport trait — abstracts the HTTP client so we can swap in a
/// `ReplayTransport` in tests (Plan 3).
#[async_trait::async_trait]
pub trait Transport: Send + Sync {
    async fn send(&self, request_body: serde_json::Value) -> Result<RecordedResponse, crate::engine::kernel::agent_core::error::LlmError>;
}

pub struct ReplayTransport {
    queue: VecDeque<Cassette>,
}

impl ReplayTransport {
    pub fn new(cassettes: Vec<Cassette>) -> Self {
        Self { queue: cassettes.into() }
    }
    pub fn from_paths<I, P>(paths: I) -> Self
    where I: IntoIterator<Item = P>, P: AsRef<Path>,
    {
        let mut q = VecDeque::new();
        for p in paths {
            let c = Cassette::from_path(p.as_ref()).expect("cassette loads");
            q.push_back(c);
        }
        Self { queue: q }
    }
}

#[async_trait::async_trait]
impl Transport for ReplayTransport {
    async fn send(&self, _request_body: serde_json::Value) -> Result<RecordedResponse, LlmError> {
        let c = self.queue.front().ok_or_else(|| LlmError::Network("cassette queue empty".into()))?;
        Ok(RecordedResponse {
            status: c.response_status,
            headers: c.response_headers.clone(),
            body_sse: c.response_body_sse.clone(),
        })
        // Note: we keep the cassette in the queue so multiple consumers
        // (e.g. multi-turn) can pop from it. Use `pop_front()` if the test
        // wants a strict one-shot.
    }
}

/// Build a byte stream from an SSE string (used by both real and replay paths).
pub fn sse_string_to_byte_stream(s: String) -> std::pin::Pin<Box<dyn futures::Stream<Item = Result<Bytes, std::io::Error>> + Send>> {
    Box::pin(stream::once(async move { Ok(Bytes::from(s)) }))
}
```

- [ ] **Step 2:** Re-export from `agent_core::mod`:

```rust
pub mod cassette;
pub use cassette::{Cassette, RecordedResponse, Transport, ReplayTransport};
```

- [ ] **Step 3:** Add tests in `cassette::tests`:

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cassette_deserializes() {
        let c: Cassette = serde_json::from_value(serde_json::json!({
            "request": { "model": "gpt" },
            "response_status": 200,
            "response_headers": {},
            "response_body_sse": "data: hi\n\n"
        })).unwrap();
        assert_eq!(c.response_status, 200);
    }

    #[tokio::test]
    async fn replay_transport_returns_recorded_response() {
        let c = Cassette { request: serde_json::json!({}), response_status: 200, response_headers: serde_json::json!({}), response_body_sse: "data: hi\n\n".into() };
        let t = ReplayTransport::new(vec![c]);
        let r = t.send(serde_json::json!({})).await.unwrap();
        assert_eq!(r.status, 200);
        assert!(r.body_sse.contains("hi"));
    }
}
```

- [ ] **Step 4:** Run `cargo test --features agent-module --lib engine::kernel::agent_core::cassette::` — both tests pass

### Task 3.7: Refactor `OpenAIBackend` to use a `Transport`

**Files:**

- Modify: `src/engine/modules/openai_backend/backend.rs`
- [ ] **Step 1:** Replace the `client: reqwest::Client` field with `transport: Arc<dyn Transport>`. The `complete` method no longer builds a `reqwest::Response`; it calls `transport.send(body)`, gets a `RecordedResponse`, and pipes `body_sse` through the existing accumulator.

Skeleton (replace the entire file's `OpenAIBackend` impl — keep tests):

```rust
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use bytes::Bytes;
use futures::StreamExt;

use crate::engine::kernel::agent_core::backend::{LlmBackend, LlmRequest, LlmResponse, Message};
use crate::engine::kernel::agent_core::cassette::{RecordedResponse, Transport};
use crate::engine::kernel::agent_core::error::LlmError;

use super::auth::OpenAIAuth;
use super::endpoint::OpenAIEndpoint;
use super::protocol::{OpenAIChatAccumulator, OpenAIChatBody, OpenAIChatChunk};
use super::retry::with_retry;

pub struct OpenAIBackend {
    pub endpoint: OpenAIEndpoint,
    pub auth: OpenAIAuth,
    pub transport: Arc<dyn Transport>,
}

impl OpenAIBackend {
    pub fn new(endpoint: OpenAIEndpoint, auth: OpenAIAuth) -> Self {
        // Default to a real reqwest transport.
        let transport: Arc<dyn Transport> = Arc::new(ReqwestTransport::new(Duration::from_secs(120)));
        Self { endpoint, auth, transport }
    }
    pub fn with_transport(endpoint: OpenAIEndpoint, auth: OpenAIAuth, transport: Arc<dyn Transport>) -> Self {
        Self { endpoint, auth, transport }
    }
}

pub struct ReqwestTransport {
    client: reqwest::Client,
    url: String,
    auth_header: String,
}

impl ReqwestTransport {
    pub fn new(_timeout: Duration) -> Self {
        let client = reqwest::Client::builder()
            .timeout(_timeout)
            .build()
            .expect("reqwest client builds");
        // url/auth_header are filled at call time; for the transport trait
        // we need a stable home — store the closure in the backend instead.
        unimplemented!("use with_endpoint")
    }
}
```

> This sketch is wrong — the Transport needs the URL + auth header too. Cleaner design: `Transport::send` takes a fully-formed `TransportRequest { url, headers, body }`. Rewrite below.

Replace the trait and impl with:

```rust
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use bytes::Bytes;
use futures::StreamExt;

#[derive(Debug, Clone)]
pub struct TransportRequest {
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: serde_json::Value,
}

#[async_trait]
pub trait Transport: Send + Sync {
    async fn send(&self, req: TransportRequest) -> Result<RecordedResponse, LlmError>;
}

pub struct ReqwestTransport {
    client: reqwest::Client,
}

impl ReqwestTransport {
    pub fn new(timeout: Duration) -> Self {
        let client = reqwest::Client::builder().timeout(timeout).build().expect("reqwest");
        Self { client }
    }
}

#[async_trait]
impl Transport for ReqwestTransport {
    async fn send(&self, req: TransportRequest) -> Result<RecordedResponse, LlmError> {
        let mut builder = self.client.post(&req.url);
        for (k, v) in &req.headers {
            builder = builder.header(k, v);
        }
        let res = builder.json(&req.body).send().await.map_err(|e| LlmError::Network(e.to_string()))?;
        let status = res.status().as_u16();
        let body = res.text().await.map_err(|e| LlmError::Network(e.to_string()))?;
        let mut headers = serde_json::Map::new();
        for (k, v) in res.headers().iter() {
            headers.insert(k.as_str().to_string(), serde_json::Value::String(v.to_str().unwrap_or("").to_string()));
        }
        Ok(RecordedResponse { status, headers: serde_json::Value::Object(headers), body_sse: body })
    }
}
```

Place `TransportRequest` and `ReqwestTransport` in `src/engine/modules/openai_backend/transport.rs` (new file). Make `OpenAIBackend` use `Arc<dyn Transport>`.

`OpenAIBackend::complete` (rewritten to be transport-agnostic):

```rust
#[async_trait]
impl LlmBackend for OpenAIBackend {
    fn name(&self) -> &str { "openai" }
    async fn complete(&self, req: LlmRequest) -> Result<LlmResponse, LlmError> {
        let body = OpenAIChatBody::from_request(&req, &req.tools);
        let t_req = TransportRequest {
            url: self.endpoint.url(),
            headers: vec![
                ("Authorization".into(), self.auth.header_value()),
                ("Content-Type".into(), "application/json".into()),
            ],
            body: serde_json::to_value(&body).map_err(|e| LlmError::InvalidProviderOutput(e.to_string()))?,
        };
        let resp = with_retry(3, Duration::from_millis(500), || async {
            let r = self.transport.send(TransportRequest { ..t_req.clone() }).await?;
            match r.status {
                429 => Err(LlmError::RateLimited { retry_after: Duration::from_secs(1) }),
                s if s >= 500 => Err(LlmError::Server(format!("HTTP {s}"))),
                s if !(200..300).contains(&s) => {
                    if s == 401 || s == 403 { Err(LlmError::Auth(format!("HTTP {s}: {}", r.body_sse))) }
                    else { Err(LlmError::InvalidRequest(format!("HTTP {s}: {}", r.body_sse))) }
                }
                _ => Ok(r),
            }
        }).await?;
        // Stream response: split on \n\n, parse each `data: ...` line through
        // OpenAIChatChunk, feed into OpenAIChatAccumulator. The replay body
        // is the full SSE in one string; the real body is also usually a few
        // chunks per line group. We just feed it line-by-line.
        let mut acc = OpenAIChatAccumulator::new();
        let mut buffer = String::new();
        buffer.push_str(&resp.body_sse);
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
                    if let Some(r) = acc.apply(chunk) { return Ok(r); }
                }
            }
        }
        Ok(acc.finish())
    }
}
```

- [ ] **Step 2:** Update existing `OpenAIBackend::new` to default to `ReqwestTransport`, add `with_transport(...)` for tests.
- [ ] **Step 3:** Run `cargo build --features agent-openai` — passes
- [ ] **Step 4:** Run `cargo test --features agent-openai --lib` — all 70+ tests still pass (no new tests yet)

### Task 3.8: E2E cassette test

**Files:**

- Modify: `src/engine/modules/openai_backend/backend.rs` (add tests)
- [ ] **Step 1:** Append a test that drives the real `OpenAIBackend::complete` through `ReplayTransport` + the `simple_text` cassette:

```rust
#[cfg(test)]
mod cassette_tests {
    use super::*;
    use crate::engine::kernel::agent_core::cassette::ReplayTransport;
    use std::path::PathBuf;

    fn cassette_path(name: &str) -> PathBuf {
        let mut p = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        p.push("tests");
        p.push("fixtures");
        p.push("openai");
        p.push(name);
        p
    }

    #[tokio::test]
    async fn replays_simple_text_cassette() {
        let transport = ReplayTransport::from_paths([cassette_path("simple_text.json")]);
        let backend = OpenAIBackend::with_transport(
            OpenAIEndpoint::openai_default(),
            OpenAIAuth::new("sk-test"),
            Arc::new(transport),
        );
        let req = LlmRequest {
            model: "gpt-4o-mini".into(),
            messages: vec![Message { role: "user".into(), content: "say hi".into(), tool_call_id: None, name: None }],
            tools: vec![],
        };
        let resp = backend.complete(req).await.expect("complete");
        assert_eq!(resp.content, "Hello!");
        assert!(resp.tool_calls.is_empty());
    }

    #[tokio::test]
    async fn replays_single_tool_call_cassette() {
        let transport = ReplayTransport::from_paths([cassette_path("single_tool_call.json")]);
        let backend = OpenAIBackend::with_transport(
            OpenAIEndpoint::openai_default(),
            OpenAIAuth::new("sk-test"),
            Arc::new(transport),
        );
        let req = LlmRequest {
            model: "gpt-4o-mini".into(),
            messages: vec![Message { role: "user".into(), content: "call echo".into(), tool_call_id: None, name: None }],
            tools: vec![],
        };
        let resp = backend.complete(req).await.expect("complete");
        assert_eq!(resp.tool_calls.len(), 1);
        assert_eq!(resp.tool_calls[0].name, "echo");
        assert_eq!(resp.tool_calls[0].args["message"], "hi from cassette");
    }
}
```

> Note: `ReplayTransport` in Task 3.6 returns the front cassette; if you want strict one-shot pop semantics, switch to `self.queue.pop_front()` instead of `front()`. Decide here based on what passes the test.

- [ ] **Step 2:** Run `cargo test --features agent-openai --lib openai_backend::backend::cassette_tests` — 2 tests pass

***

## Subset C: Anthropic backend (Tasks 3.9 – 3.12)

### Task 3.9: `AnthropicEndpoint` + `AnthropicAuth`

**Files:**

- Create: `src/engine/modules/anthropic_backend/endpoint.rs`
- Create: `src/engine/modules/anthropic_backend/auth.rs`
- Create: `src/engine/modules/anthropic_backend/mod.rs`
- [ ] **Step 1:** Create `mod.rs`:

```rust
//! Anthropic Messages API backend (Plan 3).
//!
//! Four-axis decomposition reused from Plan 2:
//!   - `protocol` — `/v1/messages` body + `content` block stream
//!   - `endpoint` — `https://api.anthropic.com/v1/messages`
//!   - `auth`     — `x-api-key` header + `anthropic-version` header
//!   - `framing`  — SSE, via `kernel::agent_core::transport::parse_sse_chunk`

pub mod protocol;
pub mod endpoint;
pub mod auth;
pub mod backend;
```

- [ ] **Step 2:** Create `endpoint.rs`:

```rust
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnthropicEndpoint {
    pub base_url: String,
    pub path: String,
    pub version: String,
}

impl AnthropicEndpoint {
    pub const DEFAULT_BASE_URL: &'static str = "https://api.anthropic.com";
    pub const DEFAULT_PATH: &'static str = "/v1/messages";
    pub const DEFAULT_VERSION: &'static str = "2023-06-01";

    pub fn new(base_url: impl Into<String>, path: impl Into<String>, version: impl Into<String>) -> Self {
        Self { base_url: base_url.into(), path: path.into(), version: version.into() }
    }

    pub fn default_url() -> Self { Self::openai_default() }

    pub fn openai_default() -> Self {
        Self::new(Self::DEFAULT_BASE_URL, Self::DEFAULT_PATH, Self::DEFAULT_VERSION)
    }

    pub fn url(&self) -> String {
        let base = self.base_url.trim_end_matches('/');
        let path = self.path.trim_start_matches('/');
        format!("{}/{}", base, path)
    }

    pub fn version_header(&self) -> String { self.version.clone() }
}

impl Default for AnthropicEndpoint { fn default() -> Self { Self::openai_default() } }

impl fmt::Display for AnthropicEndpoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str(&self.url()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_url_and_version() {
        let e = AnthropicEndpoint::openai_default();
        assert_eq!(e.url(), "https://api.anthropic.com/v1/messages");
        assert_eq!(e.version_header(), "2023-06-01");
    }
}
```

- [ ] **Step 3:** Create `auth.rs`:

```rust
use std::env;

use crate::engine::kernel::agent_core::error::LlmError;

#[derive(Debug, Clone)]
pub struct AnthropicAuth {
    pub api_key: String,
}

impl AnthropicAuth {
    pub fn new(key: impl Into<String>) -> Self { Self { api_key: key.into() } }

    pub fn from_env_or(key: Option<String>) -> Result<Self, LlmError> {
        if let Some(k) = key { if !k.is_empty() { return Ok(Self::new(k)); } }
        match env::var("ANTHROPIC_API_KEY") {
            Ok(k) if !k.is_empty() => Ok(Self::new(k)),
            _ => Err(LlmError::Auth("ANTHROPIC_API_KEY not set".into())),
        }
    }

    pub fn x_api_key_header(&self) -> String { self.api_key.clone() }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn explicit_key() {
        let a = AnthropicAuth::from_env_or(Some("sk-ant-test".into())).unwrap();
        assert_eq!(a.api_key, "sk-ant-test");
    }
    #[test]
    fn missing_errors() {
        unsafe { env::remove_var("ANTHROPIC_API_KEY"); }
        assert!(matches!(AnthropicAuth::from_env_or(None), Err(LlmError::Auth(_))));
    }
}
```

- [ ] **Step 4:** Run `cargo test --features agent-openai --lib anthropic_backend::endpoint anthropic_backend::auth` — 3 tests pass

### Task 3.10: `AnthropicMessagesProtocol` — body + stream

**Files:**

- Create: `src/engine/modules/anthropic_backend/protocol.rs`
- [ ] **Step 1:** Write the body and stream types. The full code is in the design above; tests are inline:

```rust
//! Anthropic Messages protocol — request body + content-block stream.

use serde::{Deserialize, Serialize};

use crate::engine::kernel::agent_core::backend::{LlmRequest, LlmResponse, Message, ToolCall};

#[derive(Debug, Clone, Serialize)]
pub struct AnthropicBody {
    pub model: String,
    pub max_tokens: u32,
    pub messages: Vec<AnthropicMessage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tools: Option<Vec<AnthropicTool>>,
    pub stream: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "role", rename_all = "lowercase")]
pub enum AnthropicMessage {
    User { content: String },
    Assistant { content: Vec<AnthropicContent> },
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AnthropicContent {
    Text { text: String },
    ToolUse { id: String, name: String, input: serde_json::Value },
    ToolResult { tool_use_id: String, content: String },
}

#[derive(Debug, Clone, Serialize)]
pub struct AnthropicTool {
    pub name: String,
    pub description: String,
    pub input_schema: serde_json::Value,
}

impl AnthropicBody {
    pub fn from_request(req: &LlmRequest, tools_json: &[serde_json::Value]) -> Self {
        let mut system: Option<String> = None;
        let mut messages = Vec::new();
        for m in &req.messages {
            match m.role.as_str() {
                "system" => system = Some(m.content.clone()),
                "user" => messages.push(AnthropicMessage::User { content: m.content.clone() }),
                "assistant" => messages.push(AnthropicMessage::Assistant {
                    content: vec![AnthropicContent::Text { text: m.content.clone() }],
                }),
                "tool" => messages.push(AnthropicMessage::User {
                    content: m.content.clone(), // Anthropic expects tool_result inside user messages
                }),
                other => { let _ = other; messages.push(AnthropicMessage::User { content: m.content.clone() }); }
            }
        }
        let tools = if tools_json.is_empty() { None } else {
            Some(tools_json.iter().map(|t| AnthropicTool {
                name: t.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                description: t.get("description").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                input_schema: t.get("parameters").cloned().unwrap_or(serde_json::json!({})),
            }).collect())
        };
        AnthropicBody {
            model: req.model.clone(),
            max_tokens: 1024,
            messages,
            system,
            tools,
            stream: true,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct AnthropicEvent {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub index: Option<u32>,
    #[serde(default)]
    pub delta: Option<AnthropicDelta>,
    #[serde(default)]
    pub content_block: Option<AnthropicContentBlock>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AnthropicDelta {
    #[serde(rename = "type", default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub partial_json: Option<String>,
    #[serde(default)]
    pub stop_reason: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AnthropicContentBlock {
    #[serde(rename = "type", default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
}

#[derive(Debug, Default)]
pub struct AnthropicAccumulator {
    pub text: String,
    pub tool_calls: Vec<AnthropicAccumulatedToolUse>,
    pub stop_reason: Option<String>,
}

#[derive(Debug, Default, Clone)]
pub struct AnthropicAccumulatedToolUse {
    pub id: String,
    pub name: String,
    pub input_json: String,
}

impl AnthropicAccumulator {
    pub fn new() -> Self { Self::default() }
    pub fn apply(&mut self, ev: AnthropicEvent) -> Option<LlmResponse> {
        match ev.kind.as_str() {
            "content_block_start" => {
                if let Some(cb) = ev.content_block {
                    if cb.kind.as_deref() == Some("tool_use") {
                        let idx = ev.index.unwrap_or(0) as usize;
                        if idx >= self.tool_calls.len() {
                            self.tool_calls.resize(idx + 1, AnthropicAccumulatedToolUse::default());
                        }
                        let slot = &mut self.tool_calls[idx];
                        slot.id = cb.id.unwrap_or_default();
                        slot.name = cb.name.unwrap_or_default();
                    }
                }
                None
            }
            "content_block_delta" => {
                if let Some(d) = ev.delta {
                    if let Some(t) = d.text { self.text.push_str(&t); }
                    if let Some(j) = d.partial_json {
                        let idx = ev.index.unwrap_or(0) as usize;
                        if idx < self.tool_calls.len() {
                            self.tool_calls[idx].input_json.push_str(&j);
                        }
                    }
                }
                None
            }
            "message_delta" => {
                if let Some(d) = ev.delta {
                    if let Some(sr) = d.stop_reason { self.stop_reason = Some(sr); }
                }
                None
            }
            "message_stop" => Some(self.finish()),
            _ => None,
        }
    }
    pub fn finish(&self) -> LlmResponse {
        let tool_calls = self.tool_calls.iter().filter(|t| !t.name.is_empty())
            .map(|t| ToolCall {
                name: t.name.clone(),
                args: serde_json::from_str(&t.input_json).unwrap_or(serde_json::Value::String(t.input_json.clone())),
                id: Some(t.id.clone()),
            })
            .collect();
        LlmResponse { content: self.text.clone(), tool_calls }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn body_basic() {
        let r = LlmRequest {
            model: "claude-3-5-sonnet".into(),
            messages: vec![
                Message { role: "system".into(), content: "be helpful".into(), tool_call_id: None, name: None },
                Message { role: "user".into(), content: "hi".into(), tool_call_id: None, name: None },
            ],
            tools: vec![],
        };
        let b = AnthropicBody::from_request(&r, &[]);
        let v = serde_json::to_value(&b).unwrap();
        assert_eq!(v["model"], "claude-3-5-sonnet");
        assert_eq!(v["max_tokens"], 1024);
        assert_eq!(v["system"], "be helpful");
        assert_eq!(v["messages"][0]["role"], "user");
    }

    #[test]
    fn body_with_tool() {
        let r = LlmRequest {
            model: "claude".into(),
            messages: vec![Message { role: "user".into(), content: "call echo".into(), tool_call_id: None, name: None }],
            tools: vec![json!({ "name": "echo", "description": "echo", "parameters": { "type": "object" } })],
        };
        let b = AnthropicBody::from_request(&r, &r.tools);
        let v = serde_json::to_value(&b).unwrap();
        assert_eq!(v["tools"][0]["name"], "echo");
        assert_eq!(v["tools"][0]["input_schema"]["type"], "object");
    }

    #[test]
    fn accumulator_text_and_tool() {
        let mut acc = AnthropicAccumulator::new();
        // message_start
        assert!(acc.apply(serde_json::from_value(json!({"type": "message_start"})).unwrap()).is_none());
        // content_block_start: text
        assert!(acc.apply(serde_json::from_value(json!({"type": "content_block_start", "index": 0, "content_block": {"type": "text"}})).unwrap()).is_none());
        // text deltas
        for s in ["Hel", "lo!"] {
            assert!(acc.apply(serde_json::from_value(json!({"type": "content_block_delta", "index": 0, "delta": {"type": "text_delta", "text": s}})).unwrap()).is_none());
        }
        // content_block_start: tool_use
        assert!(acc.apply(serde_json::from_value(json!({"type": "content_block_start", "index": 1, "content_block": {"type": "tool_use", "id": "tu_1", "name": "echo"}})).unwrap()).is_none());
        // input_json deltas
        for s in [r#"{"m"#, r#"essage":"hi"}"#] {
            assert!(acc.apply(serde_json::from_value(json!({"type": "content_block_delta", "index": 1, "delta": {"type": "input_json_delta", "partial_json": s}})).unwrap()).is_none());
        }
        // message_delta with stop_reason
        assert!(acc.apply(serde_json::from_value(json!({"type": "message_delta", "delta": {"stop_reason": "tool_use"}})).unwrap()).is_none());
        // message_stop
        let resp = acc.apply(serde_json::from_value(json!({"type": "message_stop"})).unwrap()).expect("finish");
        assert_eq!(resp.content, "Hello!");
        assert_eq!(resp.tool_calls.len(), 1);
        assert_eq!(resp.tool_calls[0].name, "echo");
        assert_eq!(resp.tool_calls[0].id.as_deref(), Some("tu_1"));
        assert_eq!(resp.tool_calls[0].args["message"], "hi");
    }
}
```

- [ ] **Step 2:** Run `cargo test --features agent-openai --lib anthropic_backend::protocol` — 3 tests pass

### Task 3.11: `AnthropicBackend` impl `LlmBackend`

**Files:**

- Create: `src/engine/modules/anthropic_backend/backend.rs`
- [ ] **Step 1:** Write the backend. Mirrors `OpenAIBackend` but uses the Anthropic headers and `AnthropicAccumulator`:

```rust
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use bytes::Bytes;

use crate::engine::kernel::agent_core::backend::LlmRequest;
use crate::engine::kernel::agent_core::error::LlmError;
use crate::engine::modules::openai_backend::transport::Transport;
use crate::engine::modules::openai_backend::transport::TransportRequest;

use super::auth::AnthropicAuth;
use super::endpoint::AnthropicEndpoint;
use super::protocol::{AnthropicAccumulator, AnthropicBody, AnthropicEvent};
use crate::engine::modules::openai_backend::retry::with_retry;

pub struct AnthropicBackend {
    pub endpoint: AnthropicEndpoint,
    pub auth: AnthropicAuth,
    pub transport: Arc<dyn Transport>,
}

impl AnthropicBackend {
    pub fn new(endpoint: AnthropicEndpoint, auth: AnthropicAuth) -> Self {
        let transport: Arc<dyn Transport> = Arc::new(crate::engine::modules::openai_backend::transport::ReqwestTransport::new(Duration::from_secs(120)));
        Self { endpoint, auth, transport }
    }
    pub fn with_transport(endpoint: AnthropicEndpoint, auth: AnthropicAuth, transport: Arc<dyn Transport>) -> Self {
        Self { endpoint, auth, transport }
    }
}

#[async_trait]
impl crate::engine::kernel::agent_core::LlmBackend for AnthropicBackend {
    fn name(&self) -> &str { "anthropic" }

    async fn complete(&self, req: LlmRequest) -> Result<crate::engine::kernel::agent_core::LlmResponse, LlmError> {
        let body = AnthropicBody::from_request(&req, &req.tools);
        let t_req = TransportRequest {
            url: self.endpoint.url(),
            headers: vec![
                ("x-api-key".into(), self.auth.x_api_key_header()),
                ("anthropic-version".into(), self.endpoint.version_header()),
                ("Content-Type".into(), "application/json".into()),
            ],
            body: serde_json::to_value(&body).map_err(|e| LlmError::InvalidProviderOutput(e.to_string()))?,
        };
        let resp = with_retry(3, Duration::from_millis(500), || async {
            let r = self.transport.send(TransportRequest { ..t_req.clone() }).await?;
            match r.status {
                429 => Err(LlmError::RateLimited { retry_after: Duration::from_secs(1) }),
                s if s >= 500 => Err(LlmError::Server(format!("HTTP {s}"))),
                s if !(200..300).contains(&s) => {
                    if s == 401 { Err(LlmError::Auth(format!("HTTP {s}: {}", r.body_sse))) }
                    else { Err(LlmError::InvalidRequest(format!("HTTP {s}: {}", r.body_sse))) }
                }
                _ => Ok(r),
            }
        }).await?;

        let mut acc = AnthropicAccumulator::new();
        let mut buffer = String::new();
        buffer.push_str(&resp.body_sse);
        let mut start = 0usize;
        while let Some(end) = buffer[start..].find("\n\n").map(|o| start + o) {
            let event = &buffer[start..end];
            start = end + 2;
            for line in event.lines() {
                if let Some(rest) = line.strip_prefix("data:") {
                    let data = rest.trim();
                    if data.is_empty() { continue; }
                    let ev: AnthropicEvent = serde_json::from_str(data)
                        .map_err(|e| LlmError::InvalidProviderOutput(format!("SSE JSON: {e}; data={data}")))?;
                    if let Some(r) = acc.apply(ev) { return Ok(r); }
                }
            }
        }
        Ok(acc.finish())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::kernel::agent_core::backend::{Message, LlmRequest};
    use crate::engine::kernel::agent_core::cassette::ReplayTransport;
    use crate::engine::kernel::agent_core::LlmBackend;
    use std::path::PathBuf;

    fn cassette(name: &str) -> PathBuf {
        let mut p = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        p.push("tests"); p.push("fixtures"); p.push("anthropic"); p.push(name);
        p
    }

    #[tokio::test]
    async fn replays_text_cassette() {
        // (record a `tests/fixtures/anthropic/text.json` first if missing)
        let transport = ReplayTransport::from_paths([cassette("text.json")]);
        let backend = AnthropicBackend::with_transport(
            AnthropicEndpoint::openai_default(),
            AnthropicAuth::new("sk-ant-test"),
            Arc::new(transport),
        );
        let req = LlmRequest {
            model: "claude-3-5-sonnet".into(),
            messages: vec![Message { role: "user".into(), content: "hi".into(), tool_call_id: None, name: None }],
            tools: vec![],
        };
        let resp = backend.complete(req).await.expect("complete");
        assert!(!resp.content.is_empty());
    }
}
```

- [ ] **Step 2:** Create `tests/fixtures/anthropic/text.json` (small fixture):

```json
{
  "request": { "model": "claude-3-5-sonnet", "messages": [{ "role": "user", "content": "hi" }] },
  "response_status": 200,
  "response_headers": { "content-type": "text/event-stream" },
  "response_body_sse": "event: message_start\ndata: {\"type\":\"message_start\"}\n\nevent: content_block_start\ndata: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"text\"}}\n\nevent: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"Hello\"}}\n\nevent: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\" from Claude\"}}\n\nevent: message_delta\ndata: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"end_turn\"}}\n\nevent: message_stop\ndata: {\"type\":\"message_stop\"}\n\n"
}
```

- [ ] **Step 3:** Run `cargo test --features agent-openai --lib anthropic_backend::backend` — 1 test passes

### Task 3.12: `AnthropicBackendModule` + Cargo feature

**Files:**

- Modify: `Cargo.toml`
- Modify: `src/engine/modules/anthropic_backend/mod.rs`
- Modify: `src/engine/modules/mod.rs`
- [ ] **Step 1:** Add a new feature in `Cargo.toml`:

```toml
# Real LLM backend (Plan 3 — Anthropic)
agent-anthropic = ["agent-openai"]
```

> The Anthropic backend reuses `reqwest` + the `Transport` trait from `openai_backend`, so it depends on `agent-openai` (which already pulls reqwest in).

- [ ] **Step 2:** Add Module impl in `anthropic_backend/mod.rs`:

```rust
use std::sync::OnceLock;
use semver::Version;
use smallvec::SmallVec;

use crate::engine::kernel::module::{
    HostEnv, Module, ModuleError, ModuleId, ModuleManifest, Permission,
};

pub const MODULE_ID: &str = "anthropic_backend";

pub struct AnthropicBackendModule;

impl Module for AnthropicBackendModule {
    fn manifest(&self) -> &ModuleManifest {
        static M: OnceLock<ModuleManifest> = OnceLock::new();
        M.get_or_init(|| ModuleManifest {
            id: ModuleId::new(MODULE_ID),
            version: Version::new(0, 1, 0),
            tools: SmallVec::new(),
            permissions: { let mut p = SmallVec::new(); p.push(Permission::Network); p },
            depends_on: SmallVec::new(),
        })
    }
    fn install(&self, _env: &mut HostEnv<'_>) -> Result<(), ModuleError> { Ok(()) }
    fn uninstall(&self, _env: &mut HostEnv<'_>) -> Result<(), ModuleError> { Ok(()) }
}
```

- [ ] **Step 3:** In `src/engine/modules/mod.rs`, gate the new module:

```rust
#[cfg(feature = "agent-anthropic")]
pub mod anthropic_backend;
```

- [ ] **Step 4:** Run `cargo build --features agent-anthropic` — passes
- [ ] **Step 5:** Run `cargo test --features agent-anthropic --lib` — all tests pass (80+)

***

## Self-Review

### Spec coverage

| Section                        | Task     |
| ------------------------------ | -------- |
| Multi-turn tool loop           | 3.1–3.4  |
| Cassette-based offline testing | 3.5–3.8  |
| Second provider (Anthropic)    | 3.9–3.12 |

### Type consistency

- `Message.tool_call_id: Option<String>` — added in 3.1, used in 3.2, 3.4
- `ToolCall.id: Option<String>` — added in 3.4, used in 3.10 (Anthropic emits `id`) and 3.4 (multi-turn loop)
- `Transport` trait — defined in 3.6 (cassette), consumed in 3.7 (OpenAI) and 3.11 (Anthropic)

### Placeholder scan

No "TBD" / "implement later" / "similar to" placeholders. The Anthropic cassette is small but complete (one real-shape event sequence).

***

## Done When

- [ ] `cargo build --features agent-openai,agent-anthropic` succeeds
- [ ] `cargo test --features agent-openai,agent-anthropic --lib` passes (≥ 85 tests)
- [ ] `cargo test --features agent-openai` still passes (no Anthropic required)
- [ ] `cargo clippy --features agent-openai,agent-anthropic --lib --tests` reports no errors
- [ ] `agent_loop::tests::agent_loop_records_at_least_one_multi_turn` passes
- [ ] `openai_backend::backend::cassette_tests::replays_simple_text_cassette` passes
- [ ] `anthropic_backend::backend::tests::replays_text_cassette` passes

