# Plan 4: Dev TUI (interactive TUI client over IPC)

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Provide a development-host TUI (`gearx-tui`) that talks to a running Engine process over a thin IPC protocol, letting a human drive Agents interactively, see streamed text + tool calls, and inspect available tools/agents.

**Architecture:**

1. **EngineHost** — a TCP listener embedded in the Engine process (or any process that owns an `AgentRegistry` + `BackendRegistry`). Exposes a line-delimited JSON protocol so the wire format is human-readable and easy to mock.
2. **EngineHostClient** — a typed async client used by the TUI; wraps the existing `TcpLoopbackChannel` and parses/serializes protocol messages.
3. **TUI** — `ratatui` + `crossterm`. Three panes: Agent list (top-left), Tool list (bottom-left), Conversation (right), Input (bottom). Async recv task pushes events into a `tokio::sync::mpsc` consumed by the render loop.

**Tech Stack:** all from Plan 0–3 (`ratatui 0.30.1`, `crossterm 0.29.0`, `tokio`, `serde`, `serde_json`, `bevy_ecs 0.19.0-rc.2`). No new top-level dependencies.

**Reference spec:** [`docs/superpowers/specs/2026-06-08-agent-first-class-design.md`](../specs/2026-06-08-agent-first-class-design.md) — §3.2 Dev host, §5.1 TUI.

***

## Plan Decomposition (Context)

Plan 0–3 give us: kernel types (`LlmBackend`, `Message`, `Tool`, `LlmRequest`/`LlmResponse`), an `AgentBundle` + `DecisionTrigger` runtime, a `BackendRegistry` of `MockBackend` / `OpenAIBackend` / `AnthropicBackend`, and a TCP-loopback `IpcChannel`.

Plan 4 connects those to a human. The TUI is the *dev host* half of the dual-host architecture; the same `EngineHost` IPC layer is what a future gRPC adapter (Plan 7) will mirror.

**Plan 4 deliverable:**

- A working `gearx-tui` binary that:
  - connects to a running EngineHost (started by `gearx-demo` with a new flag),
  - shows the registered Agents and Tools,
  - lets the user pick an Agent and chat with it,
  - streams text + tool calls in real time.
- E2E test that boots an in-process EngineHost (with `MockBackend`) and a TUI `App`, drives a multi-turn conversation, and asserts the rendered state.

***

## Subset A: IPC protocol (Tasks 4.1 – 4.3)

### Task 4.1: Define `HostCommand` / `HostEvent` enums

**Files:**

- Create: `src/engine/agent/dev/protocol.rs`

**Step 1:** Define the wire types. Line-delimited JSON; each `serde_json::Value` represents one frame.

```rust
//! EngineHost wire protocol (Plan 4).
//!
//! Line-delimited JSON over an `IpcChannel`. Every frame is one JSON object.

use serde::{Deserialize, Serialize};

/// Commands sent from the TUI to the EngineHost.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum HostCommand {
    /// List all registered Agents.
    ListAgents,
    /// List all registered Tools (across all Agents).
    ListTools,
    /// Send `text` as a user message to the named Agent and stream the reply.
    Prompt { agent_id: String, text: String },
    /// Reset the named Agent's history and state.
    Reset { agent_id: String },
    /// Shutdown the EngineHost (used by tests / Ctrl+C handler).
    Shutdown,
}

/// Events sent from the EngineHost to the TUI.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum HostEvent {
    /// Reply to `ListAgents`.
    Agents { items: Vec<AgentSummary> },
    /// Reply to `ListTools`.
    Tools { items: Vec<ToolSummary> },
    /// Streamed text delta from the Agent's LLM.
    TextDelta { content: String },
    /// The LLM decided to call a tool.
    ToolCall { id: String, name: String, args: serde_json::Value },
    /// The tool was invoked and produced a result.
    ToolResult { id: String, name: String, content: String },
    /// The prompt finished.
    Done { reason: String },
    /// Error during prompt execution.
    Error { message: String },
    /// Reply to `Shutdown` (sent before the connection is closed).
    Bye,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentSummary {
    pub id: String,
    pub name: String,
    pub backstory: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolSummary {
    pub name: String,
    pub description: String,
    pub owner_agent: Option<String>,
}
```

- [ ] **Step 2:** `cargo build` succeeds under `agent-dev` feature.

### Task 4.2: Wire codec (length-delimited JSON frames)

**Files:**

- Modify: `src/engine/agent/dev/protocol.rs`

**Step 1:** Add encode/decode helpers that wrap each `serde_json::Value` with a 4-byte big-endian length prefix. The existing `IpcChannel::send`/`recv` operates on raw byte chunks; this codec gives us message boundaries.

```rust
use crate::engine::kernel::platform::ipc::IpcError;

/// Encode one JSON value as `len:u32 BE || json_bytes`.
pub fn encode_frame(v: &serde_json::Value) -> Vec<u8> {
    let body = serde_json::to_vec(v).expect("serialize frame");
    let len = (body.len() as u32).to_be_bytes();
    let mut out = Vec::with_capacity(4 + body.len());
    out.extend_from_slice(&len);
    out.extend_from_slice(&body);
    out
}

/// Decode one frame from a buffered byte slice. Returns `(value, bytes_consumed)`.
pub fn decode_frame(buf: &[u8]) -> Result<(serde_json::Value, usize), IpcError> {
    if buf.len() < 4 {
        return Err(IpcError::Closed);
    }
    let len = u32::from_be_bytes([buf[0], buf[1], buf[2], buf[3]]) as usize;
    if buf.len() < 4 + len {
        return Err(IpcError::Closed);
    }
    let v: serde_json::Value = serde_json::from_slice(&buf[4..4 + len])
        .map_err(|e| IpcError::Closed)?; // close enough; richer errors later
    Ok((v, 4 + len))
}
```

- [ ] **Step 2:** Unit tests in the same file: encode then decode round-trips, partial frame returns `Closed`, oversized frame is rejected.

### Task 4.3: `EngineHostServer` (in-process)

**Files:**

- Create: `src/engine/agent/dev/server.rs`

**Step 1:** Server is a thin async task that:
  - accepts one client on a `TcpListener` bound to `127.0.0.1:0`,
  - reads frames, dispatches each `HostCommand`,
  - writes back `HostEvent`s.
  - Stops on `Shutdown` or EOF.

```rust
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use crate::engine::agent::dev::protocol::{
    decode_frame, encode_frame, AgentSummary, HostCommand, HostEvent, ToolSummary,
};
use crate::engine::kernel::agent_core::backend::BackendRegistry;
use crate::engine::kernel::platform::ipc::IpcError;

/// The state the server needs to satisfy commands.
pub struct HostState {
    pub agents: Vec<AgentSummary>,
    pub tools: Vec<ToolSummary>,
    pub backends: BackendRegistry,
}

pub async fn serve(listener: TcpListener, state: Arc<HostState>) -> Result<(), IpcError> {
    let (mut stream, _) = listener.accept().await?;
    let mut buf = Vec::new();
    let mut tmp = [0u8; 4096];
    loop {
        let n = stream.read(&mut tmp).await?;
        if n == 0 { break; }
        buf.extend_from_slice(&tmp[..n]);
        while let Ok((value, consumed)) = decode_frame(&buf) {
            // advance
            buf.drain(..consumed);
            let event = dispatch(&state, serde_json::from_value(value.clone())
                .map_err(|_| IpcError::Closed)?);
            let frame = encode_frame(&serde_json::to_value(&event)
                .expect("serialize event"));
            stream.write_all(&frame).await?;
            stream.flush().await?;
            if matches!(event, HostEvent::Bye) { return Ok(()); }
        }
    }
    Ok(())
}

fn dispatch(state: &HostState, cmd: HostCommand) -> HostEvent {
    match cmd {
        HostCommand::ListAgents => HostEvent::Agents { items: state.agents.clone() },
        HostCommand::ListTools  => HostEvent::Tools  { items: state.tools.clone() },
        HostCommand::Prompt { .. } => HostEvent::Error { message: "not yet implemented".into() },
        HostCommand::Reset { .. }  => HostEvent::Error { message: "not yet implemented".into() },
        HostCommand::Shutdown      => HostEvent::Bye,
    }
}
```

- [ ] **Step 2:** Add an integration test in `src/engine/agent/dev/server.rs`:
  - spawn `serve` with an empty `HostState`,
  - connect via `TcpLoopbackChannel`,
  - send `{"type":"list_agents"}` and assert the server replies with `{"type":"agents","items":[]}`.

- [ ] **Step 3:** `cargo test --features agent-dev` passes.

***

## Subset B: EngineHostClient + TUI shell (Tasks 4.4 – 4.6)

### Task 4.4: Typed client

**Files:**

- Create: `src/engine/agent/dev/client.rs`

**Step 1:** Async client that owns a boxed `IpcChannel` + a read buffer and exposes `send_command(cmd)` and `recv_event()`.

```rust
use crate::engine::agent::dev::protocol::{decode_frame, encode_frame, HostCommand, HostEvent};
use crate::engine::kernel::platform::ipc::{IpcChannel, IpcError};

pub struct EngineHostClient {
    channel: Box<dyn IpcChannel>,
    read_buf: Vec<u8>,
}

impl EngineHostClient {
    pub async fn connect<C: IpcChannel + 'static>(c: C) -> Result<Self, IpcError> {
        Ok(Self { channel: Box::new(c), read_buf: Vec::new() })
    }
    pub async fn send_command(&self, cmd: HostCommand) -> Result<(), IpcError> {
        let frame = encode_frame(&serde_json::to_value(&cmd).unwrap());
        self.channel.send(&frame).await
    }
    pub async fn recv_event(&mut self) -> Result<HostEvent, IpcError> {
        loop {
            if let Ok((v, consumed)) = decode_frame(&self.read_buf) {
                self.read_buf.drain(..consumed);
                return Ok(serde_json::from_value(v).unwrap());
            }
            let chunk = self.channel.recv().await?;
            self.read_buf.extend_from_slice(&chunk);
        }
    }
}
```

- [ ] **Step 2:** Test: round-trip `ListAgents` → `Agents { items: vec![] }` against a fake `IpcChannel` that yields a pre-encoded frame.

### Task 4.5: Wire `Prompt` end-to-end through `MockBackend`

**Files:**

- Modify: `src/engine/agent/dev/server.rs`

**Step 1:** Replace the `Prompt` stub with a real implementation: build a `LlmRequest` from the current per-agent message history (held in `HostState`), call `BackendRegistry::current_default().complete()`, walk the response, emit `TextDelta` + `ToolCall` + `Done`.

- [ ] **Step 2:** Test: send a `Prompt` to a server wired to `MockBackend` that returns a tool call; assert the server emits `TextDelta` (none) + `ToolCall` (id+name+args) + `Done("tool_calls")` in order.

### Task 4.6: TUI app state + render

**Files:**

- Create: `src/bin/gearx_tui/app.rs`
- Create: `src/bin/gearx_tui/main.rs`
- Create: `src/bin/gearx_tui/render.rs`
- Create: `src/bin/gearx_tui/input.rs`

**Step 1:** `App` holds `Vec<AgentSummary>`, `Vec<ToolSummary>`, `Vec<TranscriptEntry>`, `String` (input buffer), `Option<usize>` (selected agent), `EngineHostClient`.

```rust
pub enum TranscriptEntry { User(String), Assistant(String), Tool { name: String, args: serde_json::Value, result: String } }
```

**Step 2:** `main.rs` is `#[tokio::main]`; spawns a background task that pumps `recv_event` into an `mpsc::UnboundedSender<AppEvent>`. The main thread runs the ratatui event loop at ~30fps.

- [ ] **Step 3:** E2E test (gated by `agent-dev-tui`): run `App::handle_event` against a fake client; assert the `Transcript` updates as `TextDelta` / `ToolCall` / `Done` arrive.

- [ ] **Step 4:** `cargo build --features agent-dev-tui` produces a `gearx-tui` binary.

***

## Subset C: Wire it all together (Tasks 4.7 – 4.9)

### Task 4.7: Boot EngineHost from `gearx-demo`

**Files:**

- Modify: `src/demo/mod.rs`
- Modify: `src/main.rs`

**Step 1:** When the demo starts (and `agent-dev` is enabled), spawn an `EngineHostServer` on a random port and print the address to stdout. The TUI reads it via `--connect` flag.

- [ ] **Step 2:** `cargo run --features agent-dev --bin gearx-demo` prints `enginehost://127.0.0.1:NNNNN`.

### Task 4.8: Conversation round-trip E2E

**Files:**

- Create: `tests/tui_e2e.rs` (gated by `agent-dev`)

**Step 1:** Spawn an in-process `EngineHostServer` with a scripted `MockBackend` + one `AgentBundle`. Connect an `EngineHostClient`, send `ListAgents`, send a `Prompt`, drain events, assert we got `TextDelta`/`Done`.

- [ ] **Step 2:** `cargo test --features agent-dev --test tui_e2e` passes.

### Task 4.9: Update AGENTS.md

**Files:**

- Modify: `g:\Code\Rust-GearX\AGENTS.md`

**Step 1:** Add `gearx-tui` to the structure tree, the command table (`cargo run --features agent-dev-tui --bin gearx-tui`), and the conventions list (line-delimited JSON frames, `HostCommand`/`HostEvent` enums).

- [ ] **Step 2:** All previous tests still pass; `cargo test --features agent-dev,agent-openai,agent-anthropic` ≥ 110 tests.

***

## Notes

- We deliberately do **not** introduce gRPC in Plan 4. The line-delimited JSON protocol is what the future gRPC adapter (Plan 7) will wrap. TDD against the JSON form keeps Plan 4 small and Plan 7 mechanical.
- The TUI is intentionally a thin shell over `EngineHostClient`. State (transcript, selection) lives in `App`; the client is dumb.
- The `gearx-tui` binary is a *consumer* of the protocol, not a contributor. New Agents/Tools added to the Engine appear automatically.
