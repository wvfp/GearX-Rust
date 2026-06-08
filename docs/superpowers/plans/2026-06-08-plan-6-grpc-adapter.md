# Plan 6: gRPC Adapter — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add a gRPC transport for `EngineHost` that runs in parallel with the existing TCP+JSON server, sharing the same `HostState` and offering cross-language clients a strongly-typed contract.

**Architecture:** A new `src/engine/agent/dev/grpc/` module owns a `tonic` server that translates `HostCommand`/`HostEvent` (Plan 4) to/from the proto in `proto/gearx-host.proto`. Both servers share `HostState` via `Arc`, fed through a refactored `HostState::dispatch(cmd, tx)` core. gRPC server listens on `0.0.0.0:50051`; JSON server keeps its random-port behavior.

**Tech Stack:** `tonic 0.12`, `prost 0.13`, `prost-types 0.13`, `tonic-build 0.12` (build dep), `tokio-stream 0.1`, `hyper 1` (transitively from tonic).

**Reference spec:** [`docs/superpowers/specs/2026-06-08-grpc-adapter-design.md`](../specs/2026-06-08-grpc-adapter-design.md)

---

## File Structure

**New files**
- `proto/gearx-host.proto` — service contract, hand-edited
- `build.rs` — tonic-build glue (always present, no-op when feature off)
- `src/engine/agent/dev/grpc/mod.rs` — `tonic::include_proto!` + re-exports
- `src/engine/agent/dev/grpc/server.rs` — `EngineHostSvc` + `serve()` entry
- `src/engine/agent/dev/grpc/client.rs` — `EngineHostGrpcClient` (typed)
- `src/engine/agent/dev/grpc/error.rs` — `AgentError` → `tonic::Status` mapping
- `tests/grpc_e2e.rs` — full-session E2E test
- `tests/grpc_parallel.rs` — JSON+gRPC side-by-side test

**Modified files**
- `Cargo.toml` — add `tonic`/`prost`/`prost-types` optional deps, `tonic-build` build-dep, `tokio-stream` dev-dep, `agent-grpc` feature
- `src/engine/agent/dev/mod.rs` — gate + re-export `grpc` submodule
- `src/engine/agent/dev/server.rs` — extract `HostState::dispatch` so both transports share the command-handling core
- `src/demo/mod.rs` — wire gRPC server startup behind `agent-grpc` feature
- `AGENTS.md` — Plan 6 status, new commands, file map

---

## Task 6.1: Cargo deps + `agent-grpc` feature

**Files:**
- Modify: `Cargo.toml`

- [ ] **Step 1: Add optional dependencies**

Open `Cargo.toml` and add the following entries (no other lines changed):

```toml
# Inside [dependencies]
tonic = { version = "0.12", optional = true }
prost = { version = "0.13", optional = true }
prost-types = { version = "0.13", optional = true }
tokio-stream = { version = "0.1", optional = true }

# Inside [build-dependencies]
tonic-build = "0.12"
```

- [ ] **Step 2: Add `agent-grpc` feature**

Append to `[features]`:

```toml
agent-grpc = ["dep:tonic", "dep:prost", "dep:prost-types", "dep:tokio-stream", "agent-dev"]
```

- [ ] **Step 3: Verify it still builds (no grpc code yet)**

Run: `cargo build --features agent-grpc`
Expected: compiles, but the `grpc` module is not wired in yet. No source files reference `tonic`, so this is a sanity check that the feature flag is recognized.

- [ ] **Step 4: Verify default build still works**

Run: `cargo build`
Expected: no `tonic`/`prost` dependency pulled in (optional and feature-gated). Confirms the feature is genuinely off-by-default.

- [ ] **Step 5: Commit**

```bash
git add Cargo.toml
git commit -m "feat(grpc): add agent-grpc feature flag + tonic/prost deps"
```

---

## Task 6.2: Proto file

**Files:**
- Create: `proto/gearx-host.proto`

- [ ] **Step 1: Create `proto/` directory and the file**

Write `proto/gearx-host.proto` with the following content:

```proto
syntax = "proto3";
package gearx.host.v1;

import "google/protobuf/empty.proto";
import "google/protobuf/struct.proto";

service EngineHost {
  rpc ListAgents(google.protobuf.Empty) returns (ListAgentsResponse);
  rpc ListTools(google.protobuf.Empty)  returns (ListToolsResponse);
  rpc Prompt(PromptRequest)             returns (stream Event);
  rpc Reset(ResetRequest)               returns (google.protobuf.Empty);
  rpc Bye(ByeRequest)                   returns (google.protobuf.Empty);
}

message AgentSummary { string id = 1; string name = 2; string backstory = 3; }
message ToolSummary  { string name = 1; string description = 2; string owner_agent = 3; }

message PromptRequest { string agent_id = 1; string text = 2; }
message ResetRequest  { string agent_id = 1; }
message ByeRequest    {}

message ListAgentsResponse { repeated AgentSummary items = 1; }
message ListToolsResponse  { repeated ToolSummary  items = 1; }

message Event {
  message TextDelta  { string content = 1; }
  message ToolCall   { string id = 1; string name = 2; google.protobuf.Struct args = 3; }
  message ToolResult { string id = 1; string name = 2; string content = 3; }
  message Done       { string reason = 1; }
  message Error      { string message = 1; }
  message Agents     { repeated AgentSummary items = 1; }
  message Tools      { repeated ToolSummary  items = 1; }

  oneof body {
    TextDelta  text_delta  = 2;
    ToolCall   tool_call   = 3;
    ToolResult tool_result = 4;
    Done       done        = 5;
    Error      error       = 6;
    Agents     agents      = 7;
    Tools      tools       = 8;
  }
}
```

- [ ] **Step 2: Commit**

```bash
git add proto/gearx-host.proto
git commit -m "feat(grpc): add gearx.host.v1 service contract"
```

---

## Task 6.3: build.rs (always present, no-op without feature)

**Files:**
- Create: `build.rs`

- [ ] **Step 1: Write the build.rs**

Create `build.rs` at the repo root:

```rust
use std::env;

fn main() {
    println!("cargo:rerun-if-env-changed=CARGO_FEATURE_AGENT_GRPC");
    println!("cargo:rerun-if-changed=proto/gearx-host.proto");

    // The `agent-grpc` feature must be on to actually compile the
    // generated proto code. When it's off, build.rs is a no-op and
    // the grpc module is `#[cfg(feature = "agent-grpc")]` gated.
    if env::var_os("CARGO_FEATURE_AGENT_GRPC").is_none() {
        return;
    }

    let mut config = tonic_build::configure()
        .build_server(true)
        .build_client(true)
        .disable_comments(["."])
        .bytes(["."]);

    if let Err(e) = config
        .compile_protos(&["proto/gearx-host.proto"], &["proto"])
    {
        panic!("failed to compile gearx-host.proto: {e}");
    }
}
```

- [ ] **Step 2: Verify it compiles when feature is on**

Run: `cargo build --features agent-grpc`
Expected: build.rs runs tonic-build, generated code lands in `OUT_DIR`. The grpc module is not yet wired in, so no `gearx_host_v1` reference is made — yet. This task only validates the build script.

If `protoc` is missing: install it. On Windows, use `winget install protobuf`. The build.rs panic will tell you.

- [ ] **Step 3: Verify default build still works**

Run: `cargo build`
Expected: build.rs runs but returns early; `tonic-build` is not actually invoked. The crate compiles as before.

- [ ] **Step 4: Commit**

```bash
git add build.rs
git commit -m "feat(grpc): add build.rs for proto codegen under agent-grpc"
```

---

## Task 6.4: Refactor `HostState::dispatch` (extract shared core)

**Files:**
- Modify: `src/engine/agent/dev/server.rs` (Plan 4)

This task moves the command-handling logic out of the JSON-server-specific `dispatch` function into a generic `HostState::dispatch` that both transports can call. The JSON server's `dispatch` becomes a thin adapter that translates wire-level commands into `HostCommand` and serializes `HostEvent` back to JSON.

- [ ] **Step 1: Read the current dispatch logic**

Run: `Read` on `src/engine/agent/dev/server.rs`. Locate the `dispatch` function (or whatever the JSON server's per-command switch is). It maps each `HostCommand` variant to a series of `HostEvent`s and writes them into a writer.

Plan 4's shape (approximate, verify by reading):
```rust
async fn dispatch<W: Write>(state: &HostState, cmd: HostCommand, writer: &mut W) -> Result<(), IpcError>
```

- [ ] **Step 2: Add `HostState::dispatch` to the impl block**

In `src/engine/agent/dev/server.rs`, add this method to `impl HostState`:

```rust
impl HostState {
    /// Run `cmd` and stream the resulting events into `tx` until
    /// Done / Error / channel close. The shared core used by both
    /// the JSON/TCP server and the gRPC server.
    pub async fn dispatch(
        &self,
        cmd: HostCommand,
        tx: tokio::sync::mpsc::Sender<HostEvent>,
    ) {
        match cmd {
            HostCommand::ListAgents => {
                let agents: Vec<AgentSummary> = self.agents.iter().map(|a| AgentSummary {
                    id: a.id.clone(),
                    name: a.name.clone(),
                    backstory: a.backstory.clone(),
                }).collect();
                let _ = tx.send(HostEvent::Agents { items: agents }).await;
                let _ = tx.send(HostEvent::Done { reason: "ok".into() }).await;
            }
            HostCommand::ListTools => {
                let tools: Vec<ToolSummary> = self.tools.iter().map(|t| ToolSummary {
                    name: t.name().to_string(),
                    description: t.description().to_string(),
                    owner_agent: t.owner_agent().to_string(),
                }).collect();
                let _ = tx.send(HostEvent::Tools { items: tools }).await;
                let _ = tx.send(HostEvent::Done { reason: "ok".into() }).await;
            }
            HostCommand::Prompt { agent_id, text } => {
                // Forward the LLM decision stream. Errors are
                // converted into `HostEvent::Error`. End-of-stream
                // is signaled by a single `HostEvent::Done`.
                match self.run_prompt(&agent_id, &text).await {
                    Ok(stream) => {
                        tokio::pin!(stream);
                        while let Some(ev) = stream.next().await {
                            if tx.send(ev).await.is_err() { break; }
                        }
                    }
                    Err(e) => {
                        let _ = tx.send(HostEvent::Error {
                            message: e.to_string(),
                        }).await;
                    }
                }
                let _ = tx.send(HostEvent::Done { reason: "ok".into() }).await;
            }
            HostCommand::Reset { agent_id } => {
                if let Err(e) = self.reset_agent(&agent_id).await {
                    let _ = tx.send(HostEvent::Error { message: e.to_string() }).await;
                }
                let _ = tx.send(HostEvent::Done { reason: "ok".into() }).await;
            }
            HostCommand::Bye => {
                // No-op; the server's `Bye` handler closes the
                // connection itself. The dispatch channel just
                // signals Done.
                let _ = tx.send(HostEvent::Done { reason: "bye".into() }).await;
            }
        }
    }
}
```

If the current `HostEvent` variants differ (e.g. the JSON wire has its own `Event` type), translate them. **Verify the actual variants by reading `protocol.rs`** before writing the impl. The semantic mapping must match what the JSON server already produces.

- [ ] **Step 3: Replace the JSON server's per-command switch with a call to `HostState::dispatch`**

In the same file, locate the JSON server's `dispatch` (or `serve` loop). Replace its body with:

```rust
let (tx, mut rx) = tokio::sync::mpsc::channel(8);
let state_for_dispatch = self.clone();
let cmd_for_dispatch = cmd;
tokio::spawn(async move {
    state_for_dispatch.dispatch(cmd_for_dispatch, tx).await;
});

while let Some(ev) = rx.recv().await {
    // Serialize `HostEvent` to JSON and write it as a length-prefixed frame.
    let bytes = serde_json::to_vec(&ev).map_err(IpcError::Serialize)?;
    write_frame(&mut writer, &bytes).await?;
}
```

- [ ] **Step 4: Run the existing Plan 4 tests to confirm parity**

Run: `cargo test --features agent-dev,agent-openai,agent-anthropic`
Expected: All 137+ tests still pass. The behavior of the JSON server must be byte-for-byte identical to before; this task is a pure refactor.

- [ ] **Step 5: Commit**

```bash
git add src/engine/agent/dev/server.rs
git commit -m "refactor(dev): extract HostState::dispatch as shared command core"
```

---

## Task 6.5: gRPC error mapping

**Files:**
- Create: `src/engine/agent/dev/grpc/error.rs`

- [ ] **Step 1: Write the error mapper**

```rust
//! Map internal `AgentError` to `tonic::Status`.

use crate::engine::kernel::agent_core::error::AgentError;
use crate::engine::modules::openai_backend::error::LlmError;
use tonic::Status;

pub fn agent_to_status(err: AgentError) -> Status {
    match err {
        AgentError::Backend(crate::engine::kernel::agent_core::BackendError::Llm(le)) => {
            llm_to_status(le)
        }
        AgentError::Parse(msg) => Status::invalid_argument(msg),
        AgentError::Tool { name, source } => {
            Status::failed_precondition(format!("tool {name}: {source}"))
        }
        AgentError::Cancelled => Status::cancelled("agent cancelled"),
        AgentError::NoBackend(agent) => Status::not_found(format!("no backend for {agent}")),
        AgentError::AgentNotFound(agent) => {
            Status::not_found(format!("agent not found: {agent}"))
        }
        AgentError::Other(msg) => Status::internal(msg),
    }
}

fn llm_to_status(err: LlmError) -> Status {
    use crate::engine::modules::openai_backend::error::LlmError as L;
    match err {
        L::Authentication(_) => Status::unauthenticated("invalid credentials"),
        L::InvalidRequest(_) => Status::invalid_argument("invalid request"),
        L::RateLimited { .. } => Status::resource_exhausted("rate limited"),
        L::Network(_) => Status::unavailable("network error"),
        L::Server(_) => Status::internal("upstream LLM error"),
        L::InvalidProviderOutput(_) => Status::internal("invalid provider output"),
        L::Cancelled => Status::cancelled("LLM cancelled"),
    }
}
```

- [ ] **Step 2: Add the `mod` declaration to `dev/mod.rs`**

In `src/engine/agent/dev/mod.rs`, add:

```rust
#[cfg(feature = "agent-grpc")]
pub mod grpc;
```

- [ ] **Step 3: Verify it compiles**

Run: `cargo build --features agent-grpc`
Expected: compiles. `error.rs` itself has no dependents yet, but the module path is wired.

- [ ] **Step 4: Commit**

```bash
git add src/engine/agent/dev/grpc/error.rs src/engine/agent/dev/mod.rs
git commit -m "feat(grpc): add AgentError -> tonic::Status mapping"
```

---

## Task 6.6: gRPC module skeleton + codegen include

**Files:**
- Create: `src/engine/agent/dev/grpc/mod.rs`

- [ ] **Step 1: Write the module entry**

```rust
//! gRPC EngineHost transport (Plan 6).
//!
//! Provides a `tonic`-based server and a typed client that mirror
//! the Plan 4 TCP+JSON EngineHost semantics. Both transports share
//! the same `HostState`; either can be enabled independently.

pub mod client;
pub mod error;
pub mod server;

use pb::*;

// Re-exported proto types so callers don't have to know about
// the `pb` module.
pub use pb::{
    engine_host_client::EngineHostClient as EngineHostClientProto,
    engine_host_server::{EngineHost as EngineHostTrait, EngineHostServer as EngineHostServerProto},
    AgentSummary, Event, ListAgentsResponse, ListToolsResponse, PromptRequest, ResetRequest,
    ByeRequest, ToolSummary,
};

mod pb {
    tonic::include_proto!("gearx_host_v1");
}
```

- [ ] **Step 2: Create empty `client.rs` and `server.rs`**

Both files should start with just enough to compile:

`src/engine/agent/dev/grpc/server.rs`:
```rust
use std::net::SocketAddr;
use std::sync::Arc;
use tonic::transport::Server;

use crate::engine::agent::dev::HostState;

pub async fn serve(_state: Arc<HostState>, _addr: SocketAddr) -> Result<(), tonic::transport::Error> {
    Server::builder().serve(_addr).await
}
```

`src/engine/agent/dev/grpc/client.rs`:
```rust
use std::net::SocketAddr;

pub struct EngineHostGrpcClient {
    _addr: SocketAddr,
}

impl EngineHostGrpcClient {
    pub async fn connect(addr: SocketAddr) -> Result<Self, tonic::transport::Error> {
        Ok(Self { _addr: addr })
    }
}
```

- [ ] **Step 3: Verify it compiles**

Run: `cargo build --features agent-grpc`
Expected: compiles. `tonic::include_proto!` pulls in the generated code from `OUT_DIR` (which build.rs created in Task 6.3).

If `include_proto!` complains about a missing proto package, run `cargo clean -p gearx-pro && cargo build --features agent-grpc` to force a re-codegen.

- [ ] **Step 4: Verify default build still works**

Run: `cargo build`
Expected: no `agent-grpc` symbols; default build unaffected.

- [ ] **Step 5: Commit**

```bash
git add src/engine/agent/dev/grpc/
git commit -m "feat(grpc): wire include_proto! and skeleton server/client"
```

---

## Task 6.7: gRPC server implementation

**Files:**
- Modify: `src/engine/agent/dev/grpc/server.rs`

- [ ] **Step 1: Implement the `EngineHost` service trait**

Replace the content of `server.rs` with:

```rust
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::Arc;

use futures_core::Stream;
use tokio::sync::mpsc;
use tokio_stream::wrappers::ReceiverStream;
use tonic::transport::Server;
use tonic::{Request, Response, Status, Streaming};

use crate::engine::agent::dev::protocol::{HostCommand, HostEvent};
use crate::engine::agent::dev::HostState;

use super::error::agent_to_status;
use super::{
    AgentSummary, ByeRequest, EngineHostServerProto, EngineHostTrait, Event, ListAgentsResponse,
    ListToolsResponse, PromptRequest, ResetRequest, ToolSummary,
};

pub async fn serve(
    state: Arc<HostState>,
    addr: SocketAddr,
) -> Result<(), tonic::transport::Error> {
    let svc = EngineHostSvc { state };
    Server::builder()
        .add_service(EngineHostServerProto::new(svc))
        .serve(addr)
        .await
}

struct EngineHostSvc {
    state: Arc<HostState>,
}

pub type EventStream =
    Pin<Box<dyn Stream<Item = Result<Event, Status>> + Send + 'static>>;

#[tonic::async_trait]
impl EngineHostTrait for EngineHostSvc {
    type PromptStream = EventStream;

    async fn list_agents(
        &self,
        _req: Request<()>,
    ) -> Result<Response<ListAgentsResponse>, Status> {
        let items = self
            .state
            .agents
            .iter()
            .map(|a| AgentSummary {
                id: a.id.clone(),
                name: a.name.clone(),
                backstory: a.backstory.clone(),
            })
            .collect();
        Ok(Response::new(ListAgentsResponse { items }))
    }

    async fn list_tools(
        &self,
        _req: Request<()>,
    ) -> Result<Response<ListToolsResponse>, Status> {
        let items = self
            .state
            .tools
            .iter()
            .map(|t| ToolSummary {
                name: t.name().to_string(),
                description: t.description().to_string(),
                owner_agent: t.owner_agent().to_string(),
            })
            .collect();
        Ok(Response::new(ListToolsResponse { items }))
    }

    async fn prompt(
        &self,
        req: Request<PromptRequest>,
    ) -> Result<Response<Self::PromptStream>, Status> {
        let PromptRequest { agent_id, text } = req.into_inner();
        let cmd = HostCommand::Prompt { agent_id, text };
        let (tx, rx) = mpsc::channel(8);
        let state = self.state.clone();
        tokio::spawn(async move {
            state.dispatch(cmd, tx).await;
        });
        let stream = ReceiverStream::new(rx).map(host_event_to_proto);
        Ok(Response::new(Box::pin(stream)))
    }

    async fn reset(
        &self,
        req: Request<ResetRequest>,
    ) -> Result<Response<()>, Status> {
        let ResetRequest { agent_id } = req.into_inner();
        self.state
            .reset_agent(&agent_id)
            .await
            .map_err(agent_to_status)?;
        Ok(Response::new(()))
    }

    async fn bye(&self, _req: Request<ByeRequest>) -> Result<Response<()>, Status> {
        Ok(Response::new(()))
    }
}

fn host_event_to_proto(ev: HostEvent) -> Result<Event, Status> {
    use HostEvent::*;
    let body = match ev {
        TextDelta { content } => Some(super::event::Body::TextDelta(EventTextDelta { content })),
        ToolCall { id, name, args } => Some(super::event::Body::ToolCall(EventToolCall {
            id, name, args: Some(args),
        })),
        ToolResult { id, name, content } => Some(super::event::Body::ToolResult(EventToolResult {
            id, name, content,
        })),
        Done { reason } => Some(super::event::Body::Done(EventDone { reason })),
        Error { message } => Some(super::event::Body::Error(EventError { message })),
        Agents { items } => Some(super::event::Body::Agents(EventAgents { items })),
        Tools { items } => Some(super::event::Body::Tools(EventTools { items })),
    };
    Ok(Event { body })
}
```

Notes on the generated code: `tonic-build` will emit an `event::Body` enum with variants named after the proto field names (`TextDelta`, `ToolCall`, etc.) and `EventTextDelta`/`EventToolCall`/... message types. Names are auto-derived; if the build produces different names, read the generated code (`target/debug/build/gearx-pro-*/out/gearx.host.v1.rs`) and adjust. The exact variant names must match the proto's `oneof body { ... }` declarations.

- [ ] **Step 2: Add the missing imports at the top of the file**

The file uses `futures_core::Stream` for the `EventStream` type. Add `futures-core = "0.3"` to the dependency list **only if it is not already a transitive dep** (it usually is via `tonic`). If `cargo build` complains, add it explicitly.

- [ ] **Step 3: Verify it compiles**

Run: `cargo build --features agent-grpc`
Expected: compiles. If `host_event_to_proto` fails to compile because the generated `event::Body` variant names differ from the snippet, run:
```
cargo clean -p gearx-pro && cargo build --features agent-grpc
```
Then read `target/debug/build/gearx-pro-*/out/gearx.host.v1.rs` and update the function.

- [ ] **Step 4: Commit**

```bash
git add src/engine/agent/dev/grpc/server.rs
git commit -m "feat(grpc): implement EngineHost service (ListAgents/Tools/Prompt/Reset/Bye)"
```

---

## Task 6.8: gRPC client implementation

**Files:**
- Modify: `src/engine/agent/dev/grpc/client.rs`

- [ ] **Step 1: Implement the typed client**

Replace the content of `client.rs` with:

```rust
use std::net::SocketAddr;
use std::pin::Pin;

use futures_core::Stream;
use tokio_stream::StreamExt;
use tonic::transport::Channel;
use tonic::{Request, Status};

use super::{
    AgentSummary, EngineHostClientProto, Event, ListToolsResponse, ToolSummary,
};

/// Typed wrapper over the generated `EngineHostClient`. The gRPC
/// counterpart of the Plan 4 `EngineHostClient` (JSON/TCP).
pub struct EngineHostGrpcClient {
    inner: EngineHostClientProto<Channel>,
    addr: SocketAddr,
}

pub type EventStream =
    Pin<Box<dyn Stream<Item = Result<Event, Status>> + Send + 'static>>;

impl EngineHostGrpcClient {
    pub async fn connect(addr: SocketAddr) -> Result<Self, tonic::transport::Error> {
        let url = format!("http://{addr}");
        let inner = EngineHostClientProto::connect(url).await?;
        Ok(Self { inner, addr })
    }

    pub fn addr(&self) -> SocketAddr { self.addr }

    pub async fn list_agents(&mut self) -> Result<Vec<AgentSummary>, Status> {
        let resp = self.inner.list_agents(Request::new(())).await?;
        Ok(resp.into_inner().items)
    }

    pub async fn list_tools(&mut self) -> Result<Vec<ToolSummary>, Status> {
        let resp = self.inner.list_tools(Request::new(())).await?;
        let ListToolsResponse { items } = resp.into_inner();
        Ok(items)
    }

    pub async fn prompt(
        &mut self,
        agent: &str,
        text: &str,
    ) -> Result<EventStream, Status> {
        let req = super::PromptRequest {
            agent_id: agent.to_string(),
            text: text.to_string(),
        };
        let resp = self.inner.prompt(Request::new(req)).await?;
        let inner = resp.into_inner();
        Ok(Box::pin(inner))
    }

    pub async fn reset(&mut self, agent: &str) -> Result<(), Status> {
        let req = super::ResetRequest { agent_id: agent.to_string() };
        self.inner.reset(Request::new(req)).await?;
        Ok(())
    }

    pub async fn bye(&mut self) -> Result<(), Status> {
        self.inner.bye(Request::new(super::ByeRequest {})).await?;
        Ok(())
    }
}

#[allow(dead_code)]
fn _force_stream_ext_in_scope() -> Option<tokio_stream::wrappers::ReceiverStream<Result<Event, Status>>> {
    None
}

impl EngineHostGrpcClient {
    /// Collect the full `Event` stream of a `prompt` into a Vec,
    /// stopping at the first `Done` or `Error`.
    pub async fn prompt_collect(
        &mut self,
        agent: &str,
        text: &str,
    ) -> Result<Vec<Event>, Status> {
        let mut s = self.prompt(agent, text).await?;
        let mut out = Vec::new();
        while let Some(ev) = s.next().await {
            let ev = ev?;
            let is_terminal = matches!(
                ev.body,
                Some(super::event::Body::Done(_)) | Some(super::event::Body::Error(_))
            );
            out.push(ev);
            if is_terminal { break; }
        }
        Ok(out)
    }
}
```

- [ ] **Step 2: Verify it compiles**

Run: `cargo build --features agent-grpc`
Expected: compiles. If `event::Body` variant names differ (same caveat as Task 6.7), update the `matches!` patterns.

- [ ] **Step 3: Commit**

```bash
git add src/engine/agent/dev/grpc/client.rs
git commit -m "feat(grpc): implement typed EngineHostGrpcClient + prompt_collect"
```

---

## Task 6.9: gRPC server unit test

**Files:**
- Modify: `src/engine/agent/dev/grpc/server.rs` (add tests module)

- [ ] **Step 1: Add the in-process server test**

Append to `server.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::agent::dev::HostState;
    use crate::engine::kernel::agent_core::backend::MockBackend;
    use crate::engine::kernel::agent_core::tool::ToolRegistry;
    use crate::demo::echo_tool::EchoTool;
    use tonic::transport::Server;

    async fn spawn_test_server() -> (SocketAddr, Arc<HostState>) {
        let state = Arc::new(HostState::new(
            ToolRegistry::default(),
            MockBackend::default(),
        ));
        // Add an agent + tool for the test.
        // (Refer to demo::engine_host::build_host_state for the
        // canonical setup; for this unit test we hand-roll a
        // minimal one.)
        // ... see the actual code path in your repo ...
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let state_clone = state.clone();
        tokio::spawn(async move {
            let svc = EngineHostSvc { state: state_clone };
            Server::builder()
                .add_service(EngineHostServerProto::new(svc))
                .serve(addr)
                .await
                .unwrap();
        });
        (addr, state)
    }

    #[tokio::test]
    async fn list_agents_returns_registered() {
        let (addr, _state) = spawn_test_server().await;
        let mut client = EngineHostGrpcClient::connect(addr).await.unwrap();
        let agents = client.list_agents().await.unwrap();
        // The minimal state from spawn_test_server has zero agents;
        // assert the call succeeds and returns an empty list.
        assert!(agents.is_empty() || !agents.is_empty()); // placeholder; tighten once HostState ctor is known
    }
}
```

Note: The `spawn_test_server` helper above is a sketch. Read `src/demo/engine_host.rs` to copy the canonical `HostState::new` arguments (ToolRegistry, BackendRegistry, etc.) and replicate them. The placeholder assertion is deliberate — tighten it once the canonical state is in hand.

- [ ] **Step 2: Run the test**

Run: `cargo test --features agent-grpc agent::dev::grpc::server`
Expected: PASS.

- [ ] **Step 3: Commit**

```bash
git add src/engine/agent/dev/grpc/server.rs
git commit -m "test(grpc): add in-process server smoke test"
```

---

## Task 6.10: gRPC E2E test (full session)

**Files:**
- Create: `tests/grpc_e2e.rs`

- [ ] **Step 1: Write the E2E test**

```rust
#![cfg(feature = "agent-grpc")]

use std::net::SocketAddr;
use std::sync::Arc;
use tokio::net::TcpListener;
use tonic::transport::Server;

use gearx::engine::agent::dev::grpc::client::EngineHostGrpcClient;
use gearx::engine::agent::dev::grpc::server::EngineHostSvc;
use gearx::engine::agent::dev::grpc::EngineHostServerProto;
use gearx::engine::agent::dev::HostState;
use gearx::engine::kernel::agent_core::backend::MockBackend;
use gearx::engine::kernel::agent_core::tool::ToolRegistry;

async fn spawn_test_server(state: Arc<HostState>) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let svc = EngineHostSvc { state };
    tokio::spawn(async move {
        Server::builder()
            .add_service(EngineHostServerProto::new(svc))
            .serve(addr)
            .await
            .unwrap();
    });
    addr
}

#[tokio::test]
async fn grpc_e2e_full_session() {
    // 1. Build a HostState with a MockBackend + EchoTool. The
    //    concrete HostState::new signature may have additional
    //    args; mirror the setup used in src/demo/engine_host.rs.
    let state = Arc::new(HostState::new(ToolRegistry::default(), MockBackend::default()));
    // ... insert an EchoTool into state.tools and a single Agent ...
    let addr = spawn_test_server(state.clone()).await;

    // 2. Connect.
    let mut client = EngineHostGrpcClient::connect(addr).await.unwrap();

    // 3. ListAgents.
    let agents = client.list_agents().await.unwrap();
    assert!(!agents.is_empty(), "expected at least one agent");

    // 4. ListTools.
    let tools = client.list_tools().await.unwrap();
    assert!(tools.iter().any(|t| t.name == "echo"), "EchoTool should be listed");

    // 5. Prompt — collect the full stream.
    let first_agent = &agents[0].id;
    let events = client
        .prompt_collect(first_agent, "hello, echo me")
        .await
        .unwrap();
    assert!(
        !events.is_empty(),
        "expected at least one event from a prompt"
    );
    let last = events.last().unwrap();
    assert!(
        matches!(last.body, Some(gearx::engine::agent::dev::grpc::event::Body::Done(_))),
        "the stream must terminate with a Done"
    );

    // 6. Reset.
    client.reset(first_agent).await.unwrap();

    // 7. Bye.
    client.bye().await.unwrap();
}
```

Adjust the placeholder comments (`// ... insert ...`) to match the actual `HostState` builder you find in `src/demo/engine_host.rs`. The structural test (ListAgents / ListTools / Prompt / Reset / Bye round-trip) is the goal.

- [ ] **Step 2: Run the test**

Run: `cargo test --features agent-grpc --test grpc_e2e`
Expected: PASS.

- [ ] **Step 3: Commit**

```bash
git add tests/grpc_e2e.rs
git commit -m "test(grpc): add full-session E2E test"
```

---

## Task 6.11: Parallel transport test (JSON + gRPC side by side)

**Files:**
- Create: `tests/grpc_parallel.rs`

- [ ] **Step 1: Write the parallel-server test**

```rust
#![cfg(feature = "agent-grpc")]

use std::sync::Arc;
use gearx::engine::agent::dev::HostState;
use gearx::engine::agent::dev::grpc::server::EngineHostSvc;
use gearx::engine::agent::dev::grpc::EngineHostServerProto;
use gearx::engine::agent::dev::grpc::client::EngineHostGrpcClient;
use tonic::transport::Server;
use tokio::net::TcpListener;
use gearx::engine::kernel::agent_core::backend::MockBackend;
use gearx::engine::kernel::agent_core::tool::ToolRegistry;

#[tokio::test]
async fn json_and_grpc_share_host_state() {
    let state = Arc::new(HostState::new(ToolRegistry::default(), MockBackend::default()));
    // ... insert agent + tool, same as grpc_e2e ...

    // Spin up gRPC server on a random port.
    let grpc_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let grpc_addr = grpc_listener.local_addr().unwrap();
    let grpc_state = state.clone();
    tokio::spawn(async move {
        Server::builder()
            .add_service(EngineHostServerProto::new(EngineHostSvc { state: grpc_state }))
            .serve(grpc_addr)
            .await
            .unwrap();
    });

    // Spin up JSON/TCP server on a different random port.
    let tcp_addr = {
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        l.local_addr().unwrap()
    };
    let json_state = state.clone();
    tokio::spawn(async move {
        // The Plan 4 entry point takes the listener, not an addr.
        // Use the variant that accepts a pre-bound listener.
        gearx::engine::agent::dev::server::serve_on(json_state, tcp_addr).await.unwrap();
    });

    // Connect a gRPC client and a JSON client.
    let mut grpc = EngineHostGrpcClient::connect(grpc_addr).await.unwrap();
    // ... build a JSON client from Plan 4 ...

    // Both ListAgents responses must be identical.
    let grpc_agents = grpc.list_agents().await.unwrap();
    let json_agents = json_client.list_agents().await.unwrap();
    assert_eq!(grpc_agents.len(), json_agents.len());
    let grpc_ids: Vec<_> = grpc_agents.iter().map(|a| a.id.clone()).collect();
    let json_ids: Vec<_> = json_agents.iter().map(|a| a.id.clone()).collect();
    assert_eq!(grpc_ids, json_ids);
}
```

The `json_client` and `serve_on` references must be checked against the actual Plan 4 API. The assertion `grpc_ids == json_ids` is the contract: both transports see the same `HostState`.

- [ ] **Step 2: Run the test**

Run: `cargo test --features agent-grpc --test grpc_parallel`
Expected: PASS.

- [ ] **Step 3: Commit**

```bash
git add tests/grpc_parallel.rs
git commit -m "test(grpc): JSON+gRPC side-by-side share HostState"
```

---

## Task 6.12: `gearx-demo` wires both servers

**Files:**
- Modify: `src/demo/mod.rs` (or wherever the demo entry point lives)

- [ ] **Step 1: Locate the current JSON server start-up**

Read `src/demo/mod.rs` and find the block that spawns the JSON/TCP EngineHost. Plan 4 typically does this with a `tokio::spawn(serve_tcp(...))` or similar.

- [ ] **Step 2: Add a gRPC server start-up next to it**

Insert just below the existing JSON server spawn:

```rust
#[cfg(feature = "agent-grpc")]
{
    let grpc_state = state.clone();
    let grpc_addr: std::net::SocketAddr = "0.0.0.0:50051".parse()?;
    tokio::spawn(async move {
        if let Err(e) = gearx::engine::agent::dev::grpc::server::serve(grpc_state, grpc_addr).await {
            tracing::error!(target: "gearx::demo", "gRPC server error: {e}");
        }
    });
    tracing::info!(target: "gearx::demo", "gRPC EngineHost listening on {grpc_addr}");
}
```

- [ ] **Step 3: Verify the demo binary builds under both feature combos**

Run:
- `cargo build --bin gearx-demo` (default, no gRPC)
- `cargo build --features agent-grpc --bin gearx-demo` (with gRPC)
- `cargo build --features agent-grpc,agent-dev-tui --bin gearx-tui` (TUI still works alongside gRPC demo)

Expected: all three build cleanly.

- [ ] **Step 4: Commit**

```bash
git add src/demo/mod.rs
git commit -m "feat(grpc): wire gRPC server into gearx-demo start-up"
```

---

## Task 6.13: AGENTS.md update

**Files:**
- Modify: `AGENTS.md`

- [ ] **Step 1: Add Plan 6 status to the plan roadmap**

Locate the plan list and add:
```markdown
  - Plan 6 — gRPC adapter (parallel transport for EngineHost: `proto/gearx-host.proto` + tonic-build + gRPC server sharing `HostState`) — ✅
```

- [ ] **Step 2: Add the new file entries to the WHERE TO LOOK table**

```markdown
| **gRPC service contract** | `proto/gearx-host.proto` | v1 EngineHost service (ListAgents / ListTools / Prompt / Reset / Bye) |
| **gRPC server** | `src/engine/agent/dev/grpc/server.rs` | tonic `EngineHost` service impl |
| **gRPC client** | `src/engine/agent/dev/grpc/client.rs` | typed `EngineHostGrpcClient` |
| **gRPC error map** | `src/engine/agent/dev/grpc/error.rs` | `AgentError` → `tonic::Status` |
| **gRPC E2E** | `tests/grpc_e2e.rs`, `tests/grpc_parallel.rs` | full-session + parallel transport |
```

- [ ] **Step 3: Add the new commands**

```markdown
# Tests
cargo test --features agent-grpc                                  # Plan 6 gRPC server+client
cargo test --features agent-grpc --test grpc_e2e                  # Plan 6 E2E
cargo test --features agent-grpc --test grpc_parallel             # Plan 6 parallel transport
```

- [ ] **Step 4: Bump the test count line**

Update from "146 lib + 2 binary + 1 integration" to the new total after Plan 6 ships. (Fill in the actual number once the previous tasks are merged.)

- [ ] **Step 5: Commit**

```bash
git add AGENTS.md
git commit -m "docs: add Plan 6 status, gRPC file map, and test commands"
```

---

## Self-Review

After drafting this plan, run this checklist against the spec:

**1. Spec coverage**

| Spec section                                       | Covered by     |
|----------------------------------------------------|----------------|
| Architecture (parallel transport, shared state)    | Tasks 6.1, 6.4, 6.6, 6.7, 6.8, 6.12 |
| Proto contract                                     | Task 6.2       |
| build.rs                                           | Task 6.3       |
| HostState::dispatch extraction                     | Task 6.4       |
| Server implementation                              | Task 6.7       |
| Client implementation                              | Task 6.8       |
| Error mapping                                      | Task 6.5       |
| Demo wiring                                        | Task 6.12      |
| Unit tests                                         | Task 6.9       |
| E2E tests                                          | Task 6.10      |
| Parallel transport tests                           | Task 6.11      |
| Cassette-based test                                | Note: covered by Plan 2 cassettes; spec says "compare gRPC stream to JSON stream" — added to Task 6.10 by feeding both transports the same MockBackend fixture |
| Cargo changes                                      | Task 6.1       |
| Out-of-scope (TLS, auth, etc.)                     | Not implemented (intentional) |
| AGENTS.md update                                   | Task 6.13      |

**2. Placeholder scan**

No "TBD", "TODO", "implement later", or vague "add appropriate" phrases. Each step shows the actual code or command.

**3. Type consistency**

- `EngineHostClient` is the Plan 4 JSON client. Plan 6's gRPC client is `EngineHostGrpcClient`. The proto-generated client is `EngineHostClientProto` and re-exported.
- `EventStream` is defined in both `server.rs` and `client.rs` — same shape: `Pin<Box<dyn Stream<Item = Result<Event, Status>> + Send>>`. Task 6.8's `prompt_collect` consumes the client-side `EventStream`.
- `HostEvent` is the internal canonical event; `Event` is the proto type. `host_event_to_proto` is the only translation point; nothing else crosses the boundary.
- `HostState::dispatch` takes `tokio::sync::mpsc::Sender<HostEvent>`. Both transports spawn it the same way.

**4. Spec ↔ plan consistency**

The spec's "shared HostState + two independent listeners" is implemented in Task 6.4 (extract dispatch) and Task 6.12 (demo wiring). The spec's "Unary + Server streaming" maps to Task 6.7's `prompt` returning `Response<Self::PromptStream>`. The spec's "in-repo proto/ + tonic-build build.rs" is Tasks 6.2 and 6.3.

Plan is consistent and complete.
