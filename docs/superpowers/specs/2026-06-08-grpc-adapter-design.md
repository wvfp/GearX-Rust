# Plan 6: gRPC Adapter — Design

**Date:** 2026-06-08
**Status:** Draft (pre-implementation)
**Owner:** GearX-Pro engine
**Depends on:** Plan 4 (EngineHost IPC + TUI) — already shipped; Plan 5 (WASM loader) — already shipped

## Motivation

Plan 4 shipped an EngineHost over TCP+JSON frame codec. That worked
for the Rust TUI, but a JSON-over-TCP wire format is a ceiling for:

- **Cross-language clients** — game-launcher / VS Code extension / mobile
  inspector / web dashboard all want a strongly-typed contract.
- **Strongly-typed tooling** — generate Go / TypeScript / Swift clients
  from the same `.proto`.
- **Streaming semantics** — Plan 4's `Event` is already a stream of
  TextDelta / ToolCall / ToolResult / Done; gRPC server-streaming
  expresses this without bespoke framing.
- **Android dev workflow** — `adb reverse tcp:50051 tcp:50051` gives a
  Termux-side host the same connectivity as the local TUI, no
  length-prefixed JSON parsing required.

This plan adds gRPC as a **second transport** for EngineHost. The
existing TCP+JSON server stays — Plan 4 TUI is not touched.

## Goals

1. New `EngineHost` service speaks gRPC over a separate listener.
2. `HostState` (Plan 4) remains the single source of truth; both
   transports dispatch into the same command-handling path.
3. Strongly-typed `proto/gearx-host.proto` is the canonical contract.
4. gRPC server and TCP+JSON server can run side-by-side on the same
   `HostState` without cross-talk.
5. All existing tests still pass; new gRPC E2E exercises the same
   scenario as Plan 4 TUI E2E.

## Non-Goals

- Replacing Plan 4 TCP+JSON. The TCP transport stays for the in-tree TUI
  and as a minimal fallback.
- TLS. Plaintext h2c is sufficient for `127.0.0.1` and `adb reverse`
  use cases; add `tonic-tls` only when a network threat model is
  defined.
- Two-way client streaming. We use **Unary + Server streaming**, which
  matches the existing semantics exactly.
- ProtoBuf compatibility across major versions. `gearx.host.v1` is the
  only version; breaking changes go in `v2` later.

## Decisions Locked

| Question                       | Choice                                              |
|--------------------------------|-----------------------------------------------------|
| Transport relation             | **Parallel**: keep TCP+JSON, add gRPC               |
| RPC mode                       | **Unary + Server streaming** (mirrors Plan 4)       |
| Proto location                 | **In-repo `proto/` + `tonic-build` build.rs**       |
| Server architecture            | **Shared `HostState` + two independent listeners**  |

## Architecture

```
                ┌────────────────────┐
   gearx-tui ──►│  JSON/TCP server   │──┐
   (Plan 4)     │  serve_tcp(addr)   │  │
                └────────────────────┘  │
                                        │
                ┌────────────────────┐  ├──► HostState  (Arc<Mutex<…>>)
                │  gRPC server       │  │     · agents
   cross-lang ─►│  serve_grpc(addr)  │──┘     · tools
   clients      │  tonic              │        · backends
   (Plan 6)     └────────────────────┘         · memory
                                              · prompt log
```

`HostState` is wrapped in an `Arc<HostState>` so both servers share it
by reference. The two listeners are independent tokio tasks spawned
from the same `gearx-demo` start-up code; either can be omitted.

`HostState::dispatch(cmd) -> EventStream` is the shared command-handling
core. JSON server and gRPC server each translate their wire-format
command into the same `HostCommand`, then both feed results back to
their own streaming sink.

## Proto Contract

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

The `Event` message uses a nested oneof so the wire format is
self-describing: a `Prompt` stream is a sequence of `Event` with
`body` set to whichever variant is active. TextDelta/Error/Done
terminate the stream with status `OK`; an outright gRPC status error
is reserved for transport-level faults (auth, malformed request).

## Component Design

### `proto/gearx-host.proto`

The single source of truth for the contract. Hand-edited, versioned in
git. `package gearx.host.v1;` to leave room for `v2` later.

### `build.rs` (new)

Always present. Checks `std::env::var("CARGO_FEATURE_AGENT_GRPC")`; if
the feature is on, runs `tonic_build::configure().compile_protos(...)`
over `proto/gearx-host.proto`. When the feature is off, build.rs is a
no-op and the grpc module is not compiled in.

Config knobs inside build.rs:
- `protoc_arg("--experimental_allow_proto3_optional")` — for fields
  that may be absent.
- `disable_comments(["."])` — keep generated code compact.
- `bytes(["."])` — leave `string` as `String`, no `Bytes` confusion.

The generated module is consumed via
`tonic::include_proto!("gearx_host_v1")` in
`src/engine/agent/dev/grpc/mod.rs`. The build only needs `tonic-build`
+ `prost-build` as build-deps; no feature-gated build deps are
required.

### `src/engine/agent/dev/grpc/server.rs`

```rust
pub async fn serve(state: Arc<HostState>, addr: SocketAddr) -> Result<(), tonic::transport::Error> {
    let svc = EngineHostSvc { state };
    Server::builder()
        .add_service(EngineHostServer::new(svc))
        .serve(addr)
        .await
}

struct EngineHostSvc { state: Arc<HostState> }

#[tonic::async_trait]
impl EngineHost for EngineHostSvc {
    type PromptStream = tokio_stream::wrappers::ReceiverStream<Result<Event, Status>>;

    async fn list_agents(&self, _req: Request<Empty>) -> Result<Response<ListAgentsResponse>, Status> { … }
    async fn list_tools(&self, _req: Request<Empty>) -> Result<Response<ListToolsResponse>, Status> { … }
    async fn prompt(&self, req: Request<PromptRequest>) -> Result<Response<Self::PromptStream>, Status> { … }
    async fn reset(&self, req: Request<ResetRequest>) -> Result<Response<Empty>, Status> { … }
    async fn bye(&self, _req: Request<ByeRequest>) -> Result<Response<Empty>, Status> { Ok(Response::new(Empty {})) }
}
```

The `Prompt` RPC body creates an `mpsc::channel(8)` and spawns the
shared `HostState::dispatch` task to push `Event`s into it. Returns a
`ReceiverStream` that tonic streams back to the client.

### `src/engine/agent/dev/grpc/client.rs`

```rust
pub struct EngineHostGrpcClient {
    inner: EngineHostClient<tonic::transport::Channel>,
    addr: SocketAddr,
}

impl EngineHostGrpcClient {
    pub async fn connect(addr: SocketAddr) -> Result<Self, tonic::transport::Error> {
        let url = format!("http://{addr}");
        let inner = EngineHostClient::connect(url).await?;
        Ok(Self { inner, addr })
    }
    pub async fn list_agents(&mut self) -> Result<Vec<AgentSummary>, Status> { … }
    pub async fn list_tools(&mut self) -> Result<Vec<ToolSummary>, Status> { … }
    pub async fn prompt(&mut self, agent: &str, text: &str) -> Result<EventStream, Status> { … }
    pub async fn reset(&mut self, agent: &str) -> Result<(), Status> { … }
    pub async fn bye(&mut self) -> Result<(), Status> { … }
}
```

`EventStream` is a thin wrapper around `Pin<Box<dyn Stream<Item = Result<Event, Status>> + Send>>`
that yields `Event` directly on success. Mirrors the Plan 4
`EngineHostClient` API surface where it makes sense.

### `HostState::dispatch` (extract from Plan 4)

Plan 4's `server.rs::dispatch` is the JSON wire adapter. The actual
*command handling* logic is inlined there today. To avoid duplication
between JSON and gRPC, refactor:

```rust
impl HostState {
    /// Run `cmd` and stream the resulting events into `tx` until Done/Error.
    pub async fn dispatch(&self, cmd: HostCommand, tx: mpsc::Sender<HostEvent>) { … }
}
```

Both servers call `state.dispatch(cmd, tx)` and forward `HostEvent`s
to their wire format. The `HostEvent` enum (Plan 4) is the **internal
canonical event**; gRPC and JSON each translate it.

### `gearx-demo` wiring

```rust
let state = Arc::new(HostState::new(…));

// gRPC (Plan 6) — gated by `agent-grpc`
#[cfg(feature = "agent-grpc")]
{
    let grpc_state = state.clone();
    tokio::spawn(async move {
        EngineHostGrpcServer::serve(grpc_state, "0.0.0.0:50051".parse()?).await
    });
}

// JSON/TCP (Plan 4) — gated by `agent-dev`
#[cfg(feature = "agent-dev")]
{
    let tcp_state = state.clone();
    tokio::spawn(async move { serve_tcp(tcp_state, …).await });
}
```

When both features are on, both servers run. Either can be disabled
independently.

## Error Handling

| Internal error               | gRPC translation                |
|------------------------------|---------------------------------|
| `AgentError::Backend(LlmError::Authentication)`     | `Status::unauthenticated` |
| `AgentError::Backend(LlmError::InvalidRequest)`     | `Status::invalid_argument` |
| `AgentError::Backend(LlmError::RateLimited)`        | `Status::resource_exhausted` |
| `AgentError::Backend(LlmError::Network)`            | `Status::unavailable` |
| `AgentError::Backend(LlmError::Server)`             | `Status::internal` |
| `AgentError::Tool { name, source }`                 | `Status::failed_precondition` |
| `AgentError::Parse(_)`                              | `Status::invalid_argument` |
| `AgentError::Cancelled`                             | `Status::cancelled` |

`Event::Error` is reserved for **business-level** errors that
happen during a `Prompt` stream (LLM context overflow, soft refusal).

## Testing

### Unit tests

- `HostState::dispatch` round-trips a mock `MockBackend` + `EchoTool`
  for each `HostCommand` variant.
- `EngineHostGrpcClient::prompt` yields the expected `Event` sequence
  against an in-process server.

### Integration test (`tests/grpc_e2e.rs`)

- Spawn `HostState` with `MockBackend` + `EchoTool` in-process.
- Bind a `tonic` gRPC server on `127.0.0.1:0`.
- Connect an `EngineHostGrpcClient` to the bound port.
- Walk the full session: ListAgents → ListTools → Prompt → Reset → Bye.
- Assert the streamed `Event` sequence matches Plan 4's TUI E2E.

### Parallel-server test

- Same setup as above, plus also start a TCP+JSON server on another
  port.
- Connect one JSON client and one gRPC client.
- Send commands from each in interleaved order.
- Assert both see the same `HostState` (e.g., Prompt from one
  triggers TextDelta seen by neither — local to that stream; ListAgents
  reflects the shared static list).

### Cassette-based test (offline LLM)

- Reuse `tests/fixtures/openai/*.json` from Plan 2 by pointing the
  shared `HostState` at a `MockBackend` plus a `ReplayTransport`
  fixture, then comparing the gRPC client's `Event` stream
  byte-for-byte against the JSON server's stream for the same prompt.

## Cargo Changes

```toml
[dependencies]
tonic = { version = "0.12", optional = true }
prost = { version = "0.13", optional = true }
prost-types = { version = "0.13", optional = true }

[build-dependencies]
tonic-build = "0.12"

[features]
agent-grpc = ["dep:tonic", "dep:prost", "dep:prost-types", "agent-dev"]
```

`agent-grpc` pulls in `agent-dev` because both servers share
`HostState`. `tonic-build` is a build-dep (not optional) so the
generated proto code is available in `OUT_DIR`; the build.rs itself
gates compilation on the env var so off-by-default is preserved.

## Out-of-Scope

- TLS / mTLS — add `tonic-tls` once a network threat model exists.
- HTTP/1.1 / WebSocket — tonic is HTTP/2 only.
- Auth tokens — Plan 4 IPC is also unauthenticated, so parity for now.
- Live reload of `gearx.proto` without restart — clients should pin
  to `v1`.
- WASM-side gRPC binding — out of scope; WASM modules (Plan 5) talk
  to the host via the WIT-shaped import set, not via the gRPC surface.

## Migration Path

1. Land Plan 6 with both features off by default.
2. Opt-in via `--features agent-grpc` for the demo; existing Plan 4 TUI
   users see no change.
3. Once stable, document `agent-grpc` as the recommended transport
   for **non-Rust** clients.
4. JSON/TCP remains supported indefinitely for the in-tree TUI.
