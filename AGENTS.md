# PROJECT KNOWLEDGE BASE

**Stack:** Rust, wgpu 23, winit 0.30, bevy_ecs 0.15, glam 0.30, ratatui 0.29, tokio 1

## OVERVIEW
Modern modular game engine in Rust — successor to GearX-Pro C++ engine. Single-crate workspace with a stable **kernel** (`engine::kernel`, `#![deny(unsafe_code)]`), hot-pluggable **modules** (`engine::modules::*`), and two consumer binaries (`gearx-demo`, `gearx-tui`). Feature-gated optional subsystems (profiler, audio, physics, agent-module, agent-runtime, agent-openai, agent-anthropic, agent-grpc, agent-dev, agent-dev-tui, agent-wasm). Agent is a first-class citizen — ECS Agents drive in-game behavior, dev-side TUI hosts interactive sessions.

## CRITICAL QUIRKS
- **protoc 路径**: `protoc\bin\protoc.exe`（项目根目录下）。构建 `agent-grpc` 或任何 tonic/prost 功能时必须将 `G:\Code\Rust-GearX\protoc\bin` 添加到 PATH，否则 tonic-build 会报错 `PROTOC not found`。
- **Cargo.toml `edition = "2021"`** — `rust-toolchain.toml` has a non-standard `edition = "2024"` that cargo ignores. Do NOT bump edition without testing.
- **`EngineHost` IPC wire format**: 4-byte big-endian length-prefixed JSON frames over `IpcChannel`; commands are `HostCommand`, events are `HostEvent` (tagged-enum serde form `{"type": "...", ...}`). See `src/engine/agent/dev/protocol.rs`.
- **Kernel/Modules split**: `engine::kernel` holds stable traits + zero deps on impl details; `engine::modules::*` holds every concrete `impl Module` behind a feature gate.
- **`#![deny(unsafe_code)]` in `engine::kernel`** — opaque pointers are stored as `usize` (address) and cast back inside the runtime's `unsafe` blocks.
- **Agent state machine**: `Idle → Thinking → Acting → Cooldown`, controlled by `DecisionTicket` so LLM calls never block the main loop.
- **Concurrency split**: `parking_lot::RwLock` + `dashmap::DashMap` for engine-side sync; `tokio::sync::Mutex` allowed only in `engine::kernel::platform` (IPC layer).

## COMMANDS
```bash
# Build
cargo build
cargo build --release                                      # LTO + strip

# Run demo
cargo run --bin gearx-demo                                 # No agent features
cargo run --features agent-openai --bin gearx-demo         # Real OpenAI backend
cargo run --features agent-dev --bin gearx-demo            # Spawns EngineHost on random port

# TUI — connect to EngineHost (agent-dev-tui required)
cargo run --features agent-dev-tui --bin gearx-tui -- --connect 127.0.0.1:PORT
$env:GEARX_ENGINE_HOST="127.0.0.1:PORT"; cargo run --features agent-dev-tui --bin gearx-tui

# Tests — feature flags control which modules are tested
cargo test                                                 # Default (core engine only)
cargo test --features agent-module                         # Kernel + module system (Plan 0)
cargo test --features agent-runtime                        # + AgentBundle / decision loop
cargo test --features agent-dev,agent-openai,agent-anthropic   # Full agent stack (Plan 0–4)
cargo test --features agent-dev-tui                        # + TUI E2E
cargo test --features agent-wasm                           # WASM loader (Plan 5)
cargo test --features agent-wasm --test wasm_e2e           # WASM E2E scan only
cargo test --features agent-wasm,agent-dev,agent-openai,agent-anthropic   # Full stack (Plan 0–5)

# Lint
cargo clippy --features agent-dev,agent-openai,agent-anthropic --lib --tests
```

## STRUCTURE
```
gearx-pro/
├── src/
│   ├── engine/
│   │   ├── kernel/                # Stable core (#![deny(unsafe_code)])
│   │   │   ├── module.rs          # Module trait, ModuleRegistry, ModuleId, SemVer
│   │   │   ├── platform/          # ipc, path, app_data, tty
│   │   │   └── agent_core/        # LlmBackend, Tool, Message, LlmRequest/Response, memory, cassette
│   │   ├── modules/               # Feature-gated impl-Module subsystems
│   │   │   ├── agent_runtime/     # AgentBundle, AgentState, DecisionTicket, Trigger
│   │   │   ├── openai_backend/    # OpenAI HTTP backend + retry + SSE
│   │   │   ├── anthropic_backend/ # Anthropic Messages backend
│   │   │   ├── ecs_bevy/          # Bevy ECS adapter (empty, doc-only)
│   │   │   ├── render_wgpu/       # wgpu render adapter (empty, doc-only)
│   │   │   ├── wasm_loader/       # WASM module loader (agent-wasm gate)
│   │   │   └── noop_module/       # Reference/test module
│   │   ├── agent/
│   │   │   └── dev/               # EngineHost IPC + client/server + gRPC (agent-dev / agent-grpc gates)
│   │   ├── render/                # wgpu graphics backend
│   │   ├── core.rs                # GearXEngine: init, event loop, frame callback
│   │   ├── window.rs              # winit window creation helper
│   │   ├── ecs.rs                 # Transform, Camera, Mesh components + rotation_system
│   │   ├── camera.rs              # Camera trait + Perspective/Orthographic impls
│   │   ├── math.rs                # glam re-exports + helpers
│   │   └── resource.rs            # ResourceManager + hot-reload via notify
│   ├── bin/gearx_tui/             # Interactive TUI client (agent-dev-tui)
│   ├── demo/                      # Demo binary: scene + agent loop + engine-host spawn
│   ├── lib.rs                     # pub mod engine only
│   └── main.rs                    # gearx-demo entry (noop_module smoke test + DemoApp)
├── wit/                           # WIT contracts (gearx-host.wit, gearx-module.wit)
├── shaders/                       # WGSL shader files (basic.wgsl, triangle.wgsl)
└── tests/
    └── wasm_e2e.rs                # WASM E2E: builds minimal wasm, scans, verifies registry
```

## WHERE TO LOOK
| Task | Location | Notes |
|------|----------|-------|
| Engine init / game loop | `src/engine/core.rs` | GearXEngine struct, `run()` with winit event loop |
| GPU backend | `src/engine/render/backend.rs` | wgpu device/surface setup, `RenderBackend` |
| Pipeline builder | `src/engine/render/pipeline.rs` | `PipelineBuilder`, `BindGroupBuilder` |
| GPU buffers | `src/engine/render/buffer.rs` | GpuBuffer, UniformBuffer, VertexBuffer, IndexBuffer |
| Texture loading | `src/engine/render/texture.rs` | Texture, DepthTexture |
| ECS components | `src/engine/ecs.rs` | TransformComponent, CameraComponent, MeshComponent |
| Camera math | `src/engine/camera.rs` | PerspectiveCamera, OrthographicCamera, Camera trait |
| Resource mgmt | `src/engine/resource.rs` | Caching, hot-reload callbacks via notify |
| **Kernel: Module trait** | `src/engine/kernel/module.rs` | Module, ModuleId, SemVer, ModuleRegistry, HostEnv, ModuleManifest |
| **Kernel: platform IPC** | `src/engine/kernel/platform/ipc.rs` | IpcChannel trait, TcpLoopbackChannel, IpcError |
| **Kernel: agent core** | `src/engine/kernel/agent_core/` | LlmBackend, Tool, Message, LlmRequest/Response, transport, error, cassette, memory, prompt, perception |
| **Agent runtime** | `src/engine/modules/agent_runtime/` | AgentBundle, AgentState, DecisionTicket, Trigger, Persona, EcsPerception |
| **OpenAI backend** | `src/engine/modules/openai_backend/` | Auth, Endpoint, Protocol, Retry, HttpTransport — four-axis decomposition |
| **Anthropic backend** | `src/engine/modules/anthropic_backend/` | Auth, Endpoint, Protocol, backend, replay cassettes |
| **EngineHost protocol** | `src/engine/agent/dev/protocol.rs` | HostCommand/HostEvent enums + frame codec (length-prefixed JSON) |
| **EngineHost server** | `src/engine/agent/dev/server.rs` | `HostState`, `serve()`, `dispatch()` |
| **EngineHost client** | `src/engine/agent/dev/client.rs` | EngineHostClient (typed, buffered) |
| **TUI app state** | `src/engine/agent/dev/app.rs` | App, TranscriptEntry, AppAction, pump |
| **TUI binary** | `src/bin/gearx_tui/main.rs` | ratatui event loop, keymap, render |
| **Demo entry** | `src/demo/mod.rs` | Agent smoke test + scene + engine-host spawn |
| **Demo: EngineHost spawn** | `src/demo/engine_host.rs` | Builds HostState with MockBackend + EchoTool |
| **WASM loader** | `src/engine/modules/wasm_loader/` | Manifest types, WasmInstance, WasmModule, WasmModuleLoader |
| **WASM manifest** | `src/engine/modules/wasm_loader/manifest.rs` | WasmModuleManifest, CBOR codec, custom-section parser |
| **gRPC transport** | `src/engine/agent/dev/grpc/` | tonic server/client skeleton (agent-grpc gate, in progress) |
| **WIT contracts** | `wit/` | `gearx-host` / `gearx-module` WIT files (v0.2 component-model target) |
| Adding optional features | `Cargo.toml` [features] | profiler, audio, physics, agent-* |

## CONVENTIONS
- `anyhow::Result` for fallible functions; `thiserror` for library errors
- `tracing` for structured logging (`gearx::*` targets; `wgpu_hal=OFF` in default filter)
- `bytemuck::Pod + Zeroable` for GPU data structs (`#[repr(C)]`)
- `pollster::block_on` for async wgpu init (no tokio on the render path)
- `PipelineBuilder` / `BindGroupBuilder` builder pattern for GPU resources
- `BindGroupBuilder::with_texture_sampler` auto-increments binding (texture + sampler at consecutive slots)
- Bevy ECS `Schedule` with `add_systems` for system registration
- Custom `Time` struct (not bevy time) for frame timing in `core.rs`
- `ResourceManager` with hot-reload callbacks via `notify` watcher
- `GearXEngine` owns `World` + `Schedule`; frame callback receives `&mut GearXEngine` + dt
- Camera types impl `Camera` trait for view/projection/position
- `RenderBackend` stored as `Option` in `GearXEngine` — always populated after `initialize()`
- Engine ECS components use `Default` impls (no mandatory fields at spawn)
- **LLM four-axis decomposition**: `Protocol × Endpoint × Auth × Framing` — new providers compose these axes
- `OpenAIAuth::from_env_or` / `AuthOptions.bearer(options, "OPENAI_API_KEY")` env-fallback pattern
- `LlmError` typed reasons: `Authentication` / `InvalidRequest` / `RateLimited` / `Network` / `Server` / `InvalidProviderOutput` / `Cancelled`
- **Recorded cassettes** (`cassette.rs` + `ReplayTransport`) — JSON fixtures for offline LLM tests
- `EngineHost` is dev-side mirror of the runtime Agent — same Tool/Backend/Memory types, TUI-driven instead of ECS scheduler
- **WASM module loader**: `*.wasm` files with `gearx.manifest` CBOR custom section = first-class `impl Module`. Permission gating by manifest; v0.1 uses core wasm with WIT-aligned imports
- `#[allow(dead_code)]` accepted in `demo.rs` for `texture` field

## INSTRUCTION FILES
- **`src/engine/AGENTS.md`** — engine module-specific guidance (ECS systems, render patterns, camera traits). Reference for engine internals.

## PLAN ROADMAP
| Plan | Status | Description |
|------|--------|-------------|
| Plan 0 | ✅ | Foundation (kernel + Module system) |
| Plan 1 | ✅ | Runtime Agent v0 (AgentBundle, MockBackend, EchoTool) |
| Plan 2 | ✅ | OpenAI-compatible HTTP backend (typed LlmError, SSE, retry) |
| Plan 3 | ✅ | Multi-provider (Anthropic + tool history replay + cassettes) |
| Plan 4 | ✅ | Dev TUI (EngineHost IPC + gearx-tui) |
| Plan 5 | ✅ | WASM module loader (full Module parity, core wasm + WIT imports) |
| Plan 6 | 🚧 | gRPC adapter (tonic server/client skeleton under `agent-grpc`, in progress) |
| Plan 7+ | 🔲 | In-tree WASM SDK, component-model migration |

## ANTI-PATTERNS (THIS PROJECT)
- No `unsafe` blocks beyond unavoidable wgpu surface creation (SAFETY commented) and platform IPC shims
- No type erasure — Rust strict typing throughout
- `unsafe impl Send/Sync` forbidden in `engine::kernel` — use `usize` addresses
- `bevy_ecs` `#[derive(Component)]` works on enums — don't replace with structs needlessly
- No ECS query in engine core — `run()` callback responsible for world access
- `schedule.add_systems(rotation_system)` registered in `demo.rs`, not in engine core
- GPU adapter selection: `HighPerformance`, no fallback

## TESTING NOTES
- Feature flags gate module availability — tests for a specific module require that feature
- WASM E2E test (`tests/wasm_e2e.rs`) builds minimal wasm from `wasm_encoder`, injects manifest, scans via `WasmModuleLoader`
- Cassette fixtures for offline LLM tests in `tests/fixtures/cassettes/` (`.bin` gitignored)
- `assets/textures/` expected at runtime
- `tempfile` for WASM test temp directories
