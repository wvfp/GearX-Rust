# PROJECT KNOWLEDGE BASE

**Generated:** 2026-06-08
**Stack:** Rust, wgpu 23, winit 0.30, bevy_ecs 0.15, glam 0.30, ratatui 0.29, tokio 1

## OVERVIEW
Modern modular game engine in Rust — successor to GearX-Pro C++ engine. Single-crate workspace with a stable **kernel** (`engine::kernel`), hot-pluggable **modules** (`engine::modules::*`), and two consumer binaries (`gearx-demo`, `gearx-tui`). Agent is a first-class citizen: a dev-side TUI hosts interactive sessions, runtime-side ECS Agents drive in-game behavior. Feature-gated optional subsystems (profiler, audio, physics, agent-runtime, agent-openai, agent-anthropic, agent-grpc, agent-dev, agent-dev-tui, agent-wasm).

## STRUCTURE
```
gearx-pro/
├── src/
│   ├── engine/
│   │   ├── kernel/                # Stable core (Linux-like vmlinux)
│   │   │   ├── module.rs          # Module trait, ModuleRegistry, ModuleId, SemVer
│   │   │   ├── platform/          # ipc, path, app_data, tty
│   │   │   └── agent_core/        # LlmBackend, Tool, Message, LlmRequest/Response
│   │   ├── modules/               # Feature-gated impl-Module subsystems
│   │   │   ├── agent_runtime/     # AgentBundle, AgentState, DecisionTicket, Trigger
│   │   │   ├── openai_backend/    # OpenAI-compatible HTTP backend + retry
│   │   │   ├── anthropic_backend/ # Anthropic Messages backend
│   │   │   ├── ecs_bevy/          # Bevy ECS adapter
│   │   │   ├── render_wgpu/       # wgpu render adapter
│   │   │   ├── wasm_loader/       # WASM module loader (Plan 5, gated by agent-wasm)
│   │   │   └── noop_module/       # Reference / test module
│   │   ├── agent/
│   │   │   └── dev/               # EngineHost IPC + typed client (gated by agent-dev)
│   │   ├── render/                # wgpu graphics backend
│   │   ├── core.rs                # GearXEngine main loop
│   │   ├── ecs.rs                 # Bevy ECS components/systems
│   │   ├── camera.rs              # Camera trait + impls
│   │   ├── math.rs                # glam re-exports + helpers
│   │   └── resource.rs            # ResourceManager + hot-reload
│   ├── bin/
│   │   └── gearx_tui/             # Interactive TUI client (Plan 4)
│   ├── demo/                      # gearx-demo binary (scene + agent loop + engine-host spawn)
│   ├── main.rs                    # Demo binary entry
│   └── lib.rs                     # Library root
├── wit/                           # WIT contracts (Plan 5 host + module)
├── shaders/                       # WGSL shader files
├── Cargo.toml
└── rust-toolchain.toml
```

## WHERE TO LOOK
| Task | Location | Notes |
|------|----------|-------|
| Engine init / game loop | `src/engine/core.rs` | GearXEngine struct, event loop, frame callback |
| GPU rendering init | `src/engine/render/backend.rs` | wgpu device/surface setup |
| Pipeline creation | `src/engine/render/pipeline.rs` | PipelineBuilder, BindGroupBuilder |
| GPU buffers | `src/engine/render/buffer.rs` | GpuBuffer, UniformBuffer, VertexBuffer, IndexBuffer |
| Texture loading | `src/engine/render/texture.rs` | Texture, DepthTexture |
| ECS components | `src/engine/ecs.rs` | Transform, Camera, Mesh components |
| Camera math | `src/engine/camera.rs` | PerspectiveCamera, OrthographicCamera |
| Resource mgmt | `src/engine/resource.rs` | Caching, hot-reload via notify |
| **Kernel: Module trait** | `src/engine/kernel/module.rs` | Module, ModuleId, SemVer, ModuleRegistry, HostEnv |
| **Kernel: platform IPC** | `src/engine/kernel/platform/ipc.rs` | IpcChannel trait, TcpLoopbackChannel, IpcError |
| **Kernel: agent core** | `src/engine/kernel/agent_core/` | LlmBackend, Tool, Message, LlmRequest, LlmResponse, transport, error, cassette |
| **Agent runtime** | `src/engine/modules/agent_runtime/` | AgentBundle, AgentState, DecisionTicket, Trigger, Persona |
| **OpenAI backend** | `src/engine/modules/openai_backend/` | Auth, Endpoint, Protocol, Retry, HttpTransport |
| **Anthropic backend** | `src/engine/modules/anthropic_backend/` | Auth, Endpoint, Protocol, backend, replay cassettes |
| **EngineHost wire protocol** | `src/engine/agent/dev/protocol.rs` | HostCommand / HostEvent enums + frame codec |
| **EngineHost server** | `src/engine/agent/dev/server.rs` | serve(), dispatch(), run_prompt(), HostState |
| **EngineHost client** | `src/engine/agent/dev/client.rs` | EngineHostClient (typed, buffered) |
| **TUI app state** | `src/engine/agent/dev/app.rs` | App, TranscriptEntry, AppAction, pump |
| **TUI binary** | `src/bin/gearx_tui/main.rs` | ratatui event loop, keymap, render |
| **Demo entry** | `src/demo/mod.rs` | Agent smoke test + scene + engine-host spawn |
| **Demo: EngineHost spawn** | `src/demo/engine_host.rs` | Builds HostState with MockBackend + EchoTool |
| **WASM module loader** | `src/engine/modules/wasm_loader/` | Manifest types, WasmInstance, WasmModule adapter, WasmModuleLoader |
| **WASM loader: manifest** | `src/engine/modules/wasm_loader/manifest.rs` | `WasmModuleManifest`, CBOR codec, custom-section parser |
| **WIT contracts** | `wit/` | `gearx-host` / `gearx-module` WIT files (v0.2 component-model target) |
| Adding optional features | `Cargo.toml` [features] | profiler, audio, physics, agent-* |

## CONVENTIONS
- `PipelineBuilder` / `BindGroupBuilder` builder pattern for GPU resources
- `anyhow::Result` for fallible functions; `thiserror` for library errors
- `tracing` for structured logging (`gearx::*` targets)
- `bytemuck::Pod + Zeroable` for GPU data structs (`#[repr(C)]`)
- `pollster::block_on` for async wgpu init (no tokio on the render path)
- `parking_lot::RwLock` and `dashmap::DashMap` for concurrency
- `tokio::sync::Mutex` is allowed inside `engine::kernel::platform` (IPC layer); engine-side sync primitives stay `parking_lot`
- Feature flags for optional deps (profiler, audio, physics, agent-*)
- Bevy ECS `Schedule` with `add_systems` for system registration
- **Kernel/Modules split**: `engine::kernel` holds stable traits + zero deps on impl details; `engine::modules::*` holds every concrete `impl Module` behind a feature gate
- **`#![deny(unsafe_code)]` in `engine::kernel`** — to keep an opaque pointer Send+Sync, store it as `usize` (address) and cast back inside the runtime's own `unsafe` block
- **EngineHost IPC**: 4-byte big-endian length-prefixed JSON frames over `IpcChannel`; commands are `HostCommand`, events are `HostEvent` (tagged-enum serde form `{"type": "...", ...}`)
- **Agent state machine**: `Idle → Thinking → Acting → Cooldown`, controlled by `DecisionTicket` so the LLM call never blocks the main loop
- **Tool history**: `Message` carries optional `tool_call_id` + `name`; tool results round-trip as `role: "tool"` so the backend can correlate multi-turn tool chains

## ANTI-PATTERNS (THIS PROJECT)
- `#[allow(dead_code)]` used in demo.rs for `texture` field — accepted demo pattern
- No `unsafe` blocks beyond unavoidable wgpu surface creation (SAFETY commented) and platform IPC shims
- No `as any` / type erasure — Rust strict typing throughout
- `unsafe impl Send/Sync` is forbidden in `engine::kernel` — use `usize` addresses
- `bevy_ecs` `#[derive(Component)]` works on enums when variants and their fields are `Component`-able — do not replace with structs needlessly

## UNIQUE STYLES
- `crate::engine::math` re-exports glam with convenience functions (`rotate_x`, `perspective`, etc.)
- Custom `Time` struct (not bevy time) for frame timing
- `ResourceManager` with hot-reload callbacks via `notify` watcher
- `BindGroupBuilder::with_texture_sampler` auto-increments binding (texture + sampler at consecutive slots)
- **LLM four-axis decomposition** (adopted from OpenNoval): `Protocol × Endpoint × Auth × Framing` — new providers plug in by composing these four axes
- **`OpenAIAuth::from_env_or`** and **`AuthOptions.bearer(options, "OPENAI_API_KEY")`** env-fallback pattern
- **`LlmError` typed reasons** (`Authentication` / `InvalidRequest` / `RateLimited` / `Network` / `Server` / `InvalidProviderOutput` / `Cancelled`) — provider crates map raw errors into this enum
- **Recorded cassettes** (`cassette.rs` + `ReplayTransport`) — JSON fixtures for offline LLM tests, no network required
- **`EngineHost` is the dev-side mirror of the runtime Agent** — same Tool/Backend/Memory types, but driven from a TUI instead of the ECS scheduler
- **WASM module loader**: `*.wasm` files with a `gearx.manifest` CBOR custom section are first-class `impl Module`. Permission gating by manifest; v0.1 uses core wasm with WIT-aligned imports, v0.2 migrates to component model.

## COMMANDS
```bash
# Build
cargo build                                                # Debug build
cargo build --release                                      # Release build (LTO, strip)

# Run demo
cargo run --bin gearx-demo                                 # Default (no agent features)
cargo run --features agent-openai --bin gearx-demo         # + real OpenAI backend
cargo run --features agent-dev --bin gearx-demo            # + spawns EngineHost on a random port

# TUI (Plan 4) — connect to the EngineHost spawned by gearx-demo
cargo run --features agent-dev-tui --bin gearx-tui -- --connect 127.0.0.1:PORT
GEARX_ENGINE_HOST=127.0.0.1:PORT cargo run --features agent-dev-tui --bin gearx-tui

# Tests
cargo test                                                 # Default features
cargo test --features agent-module                         # Plan 0 kernel + module system
cargo test --features agent-runtime                        # + AgentBundle / decision loop
cargo test --features agent-dev,agent-openai,agent-anthropic   # Full agent stack (Plan 0–4)
cargo test --features agent-dev-tui                        # + TUI E2E
cargo test --features agent-wasm                           # Plan 5 WASM loader
cargo test --features agent-wasm --test wasm_e2e           # Plan 5 E2E scan
cargo test --features agent-wasm,agent-dev,agent-openai,agent-anthropic   # Full stack (Plan 0–5)

# Lint
cargo clippy --features agent-dev,agent-openai,agent-anthropic --lib --tests
```

## TUI USAGE (gearx-tui)
- **Layout**: status bar (top) · agents + tools sidebar (left) · transcript (right) · input box (bottom)
- **Keys**:
  - `↑` / `↓` — select an agent
  - `Enter` — send current input as a `Prompt` to the selected agent
  - `Backspace` — edit the input buffer
  - `Esc` / `Ctrl-C` — quit
- **Connection**: TUI is a dumb consumer; it reads `HostEvent`s and renders. New Agents/Tools added to the Engine appear after a `ListAgents` / `ListTools` round-trip
- **Protocol**: line-delimited JSON over TCP; see `src/engine/agent/dev/protocol.rs`

## NOTES
- `rust-toolchain.toml` sets `channel = "stable"` with `edition = "2024"`
- GPU adapter selection: `HighPerformance`, no fallback
- `assets/textures/` expected at runtime
- Test counts (as of 2026-06-08): 146 lib + 2 binary + 1 integration tests pass with `agent-wasm,agent-dev,agent-openai,agent-anthropic` (was 137 + 2)
- Android v0.1 target uses Termux + bootstrap script; TUI works on-device via `GEARX_ENGINE_HOST=...` over `adb reverse`
- **Plan roadmap**:
  - Plan 0 — Foundation (kernel + Module system) — ✅
  - Plan 1 — Runtime Agent v0 (AgentBundle, MockBackend, EchoTool demo) — ✅
  - Plan 2 — OpenAI-compatible HTTP backend (typed LlmError, SSE, retry) — ✅
  - Plan 3 — Multi-provider (Anthropic + tool history replay + cassettes) — ✅
  - Plan 4 — Dev TUI (EngineHost IPC + gearx-tui) — ✅
  - Plan 5 — WASM module loader (full Module parity, core wasm + WIT-aligned imports, permission gating, hot-reload) — ✅
  - Plan 6+ — gRPC adapter, in-tree WASM SDK, component-model migration
