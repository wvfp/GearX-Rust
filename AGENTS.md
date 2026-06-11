# PROJECT KNOWLEDGE BASE

## TOOL USAGE (MANDATORY — ALL AGENTS MUST FOLLOW)

### Code Search: CodeGraph is the PRIMARY tool
- **ALWAYS** call `codegraph_explore` FIRST for any codebase question
- **NEVER** use Grep/Glob/Read as the first tool for code understanding
- **ALWAYS** prefer codegraph tools over raw text search tools

| Goal | Tool |
|------|------|
| "Where is X?", "How does X work?", "Show me the code for X" | `codegraph_explore(query=...)` ← PRIMARY |
| "Find symbol named authService" | `codegraph_search(query="authService")` |
| "What functions does X call?" | `codegraph_callees(symbol="X")` |
| "What calls X?" | `codegraph_callers(symbol="X")` |
| "What breaks if I change X?" | `codegraph_impact(symbol="X")` |
| "Show the full body of X" (after explore) | `codegraph_node(symbol="X", includeCode=true)` |
| "Show project file tree" | `codegraph_files(path="crates")` |
| Fallback (only when codegraph returns nothing) | Grep / Glob / Read |

### Decision Flow
```
1. codegraph_explore(query)       → try this first
2. codegraph_search(query)        → if explore doesn't find it
3. codegraph_node(symbol)         → if you need full body
4. Grep / Glob / Read             → ONLY as last resort
```

### Index Maintenance (MANDATORY)
- **BEFORE any codegraph query**, run `codegraph index` in project root to ensure fresh results
- After significant code changes, always re-index: `codegraph index`
- Stale index = wrong results. Never skip re-index.

**Stack:** Rust, wgpu 29, winit 0.30, bevy_ecs 0.19-rc, glam 0.33, ratatui 0.30, tokio 1

## OVERVIEW
Modern modular game engine in Rust — successor to GearX-Pro C++ engine. Workspace with 6 crates: `gearx` (engine + editor + TUI), `gearx-kernel-types` (shared types), `gearx-sdk` (WASM SDK), `gearx-sdk-macros` (proc macros), `gearx-sdk-cli` (CLI tools), plus 7 examples (asteroids, sprite-demo, audio-demo, animated-sprite, tilemap-demo, text-demo, ui-demo). Stable **kernel** (`engine::kernel`, `#![deny(unsafe_code)]`), hot-pluggable **modules** (`engine::modules::*`), and two binaries: `gearx` (editor/game) and `gearx-tui` (dev TUI). Feature-gated optional subsystems (profiler, audio, physics, agent-*). Agent is a first-class citizen — ECS Agents drive in-game behavior, dev-side TUI hosts interactive sessions.

## CRITICAL QUIRKS
- **protoc path**: `protoc\bin\protoc.exe`（项目根目录）。构建 `agent-grpc` 或任何 tonic/prost 功能时必须将此目录加入 PATH，否则 tonic-build 会报错 `PROTOC not found`。
- **Cargo.toml `edition = "2021"`** — `rust-toolchain.toml` has a non-standard `edition = "2024"` that cargo ignores. Do NOT bump edition without testing.
- **`EngineHost` IPC wire format**: 4-byte big-endian length-prefixed JSON frames over `IpcChannel`; commands are `HostCommand`, events are `HostEvent` (tagged-enum serde form `{"type": "...", ...}`). See `crates/gearx/src/engine/agent/dev/protocol.rs`.
- **Kernel/Modules split**: `engine::kernel` holds stable traits + zero deps on impl details; `engine::modules::*` holds every concrete `impl Module` behind a feature gate.
- **`#![deny(unsafe_code)]` in `engine::kernel`** — opaque pointers are stored as `usize` (address) and cast back inside the runtime's `unsafe` blocks.
- **Agent state machine**: `Idle → Thinking → Acting → Cooldown`, controlled by `DecisionTicket` so LLM calls never block the main loop.
- **Concurrency split**: `parking_lot::RwLock` + `dashmap::DashMap` for engine-side sync; `tokio::sync::Mutex` allowed only in `engine::kernel::platform` (IPC layer).

## COMMANDS
```bash
# Build
cargo build
cargo build --release                    # LTO + strip

# Run binaries
cargo run --bin gearx                     # Editor mode (default feature)
cargo run --bin gearx -- --play scene     # Play mode, skip editor
cargo run --bin gearx-tui -- --connect 127.0.0.1:PORT   # TUI (agent-dev-tui)

# Run examples
cargo run --example asteroids
cargo run --example sprite-demo
cargo run --example audio-demo
cargo run --example animated-sprite
cargo run --example tilemap-demo
cargo run --example text-demo
cargo run --example ui-demo
cargo run --example resizable-demo

# Tests — feature flags control which modules are tested
cargo test                                                  # Core engine only
cargo test --features agent-module                          # Kernel + module system
cargo test --features agent-runtime                         # + AgentBundle / decision loop
cargo test --features agent-dev,agent-openai,agent-anthropic  # Full agent stack
cargo test --features agent-dev-tui                         # + TUI E2E
cargo test --features agent-wasm                            # WASM loader
cargo test --features agent-wasm --test wasm_e2e            # WASM E2E scan only
cargo test --features agent-wasm,agent-dev,agent-openai,agent-anthropic  # Full stack
cargo test -p gearx-sdk                                     # SDK tests
cargo test -p gearx-kernel-types                            # Kernel types tests

# Lint
cargo clippy --features agent-dev,agent-openai,agent-anthropic --lib --tests
```

## STRUCTURE
```
gearx-pro/
├── crates/
│   ├── gearx/                       # Main engine crate
│   │   ├── src/
│   │   │   ├── bin/
│   │   │   │   ├── gearx/           # Editor binary (requires "editor" feature)
│   │   │   │   │   └── main.rs
│   │   │   │   └── gearx_tui/       # TUI remote debug binary (agent-dev-tui)
│   │   │   │       └── main.rs
│   │   │   ├── demo/                # Demo library module (agent_loop, scene, etc.)
│   │   │   └── engine/
│   │   │       ├── kernel/          # Stable core (#![deny(unsafe_code)])
│   │   │       │   ├── mod.rs
│   │   │       │   ├── module.rs    # Module trait, ModuleRegistry, ModuleManifest
│   │   │       │   ├── platform/    # ipc, path, app_data, tty
│   │   │       │   └── agent_core/  # LlmBackend, Tool, Message, memory, cassette
│   │   │       ├── modules/         # Feature-gated impl-Module subsystems
│   │   │       │   ├── agent_runtime/
│   │   │       │   ├── openai_backend/
│   │   │       │   ├── anthropic_backend/
│   │   │       │   ├── ecs_bevy/
│   │   │       │   ├── render_wgpu/
│   │   │       │   ├── wasm_loader/
│   │   │       │   └── noop_module/
│   │   │       ├── agent/dev/       # EngineHost IPC + client/server + gRPC
│   │   │       │   ├── protocol.rs, server.rs, client.rs, app.rs
│   │   │       │   └── grpc/       # tonic skeleton (agent-grpc)
│   │   │       ├── render/         # wgpu graphics backend
│   │   │       ├── audio/          # Audio manager (kira)
│   │   │       ├── physics/        # Physics (rapier2d)
│   │   │       ├── ecs/            # ECS components + systems
│   │   │       │   ├── components/ # sprite, slot, skill, state_machine, etc.
│   │   │       │   └── systems/    # velocity, acceleration, aabb, lifetime
│   │   │       ├── content/        # tilemap, text, font
│   │   │       ├── ui/             # UI system (panel, button, label)
│   │   │       ├── input/          # Input state, axis/button mapping, gamepad
│   │   │       ├── scene/          # Scene save/load/migrate
│   │   │       ├── editor/         # Editor app + mode
│   │   │       ├── assets/         # glTF loader
│   │   │       ├── core.rs         # GearXEngine: init, event loop, frame callback
│   │   │       ├── ecs.rs          # Transform, Camera, Mesh components
│   │   │       ├── camera.rs       # Camera trait + Perspective/Orthographic
│   │   │       ├── math.rs         # glam re-exports + helpers
│   │   │       ├── config.rs       # Engine configuration
│   │   │       ├── error.rs        # Error types, panic hook
│   │   │       ├── resource.rs     # ResourceManager + hot-reload
│   │   │       └── window.rs       # winit window creation
│   │   ├── tests/                  # End-to-end tests (19 files)
│   │   └── build.rs
│   ├── gearx-kernel-types/         # Shared types (ModuleId, SemVer, Permission, etc.)
│   ├── gearx-sdk-macros/           # Proc macros (#[tool])
│   ├── gearx-sdk/                  # WASM module authoring SDK
│   └── gearx-sdk-cli/              # CLI tool for WASM module workflow
├── examples/                       # 7 game examples + greeter_wasm
│   ├── asteroids/
│   ├── sprite-demo/
│   ├── audio-demo/
│   ├── animated-sprite/
│   ├── tilemap-demo/
│   ├── text-demo/
│   ├── ui-demo/
│   ├── resizable-demo/
│   └── greeter_wasm/               # WASM module example (excluded from workspace)
├── shaders/                        # WGSL shaders
├── wit/                            # WIT contracts
└── AGENTS.md
```

## WHERE TO LOOK
| Task | Location | Notes |
|------|----------|-------|
| Engine init / game loop | `crates/gearx/src/engine/core.rs` | GearXEngine struct, `run()` with winit event loop |
| GPU backend | `crates/gearx/src/engine/render/` | wgpu device/surface, pipeline, buffers, textures |
| Sprite rendering | `crates/gearx/src/engine/render/sprite_*` | Sprite batcher + pipeline |
| Animation | `crates/gearx/src/engine/render/animation.rs` | AnimationClip, AnimationPlayer |
| Atlas system | `crates/gearx/src/engine/render/atlas.rs` | AtlasGpu, AtlasRegistry, AtlasRegion |
| ECS components | `crates/gearx/src/engine/ecs/components/` | sprite, slot, skill, state_machine, pool, etc. |
| ECS systems | `crates/gearx/src/engine/ecs/systems/` | velocity, acceleration, aabb, lifetime |
| Camera | `crates/gearx/src/engine/camera.rs` | Camera trait + Perspective/Orthographic |
| Input system | `crates/gearx/src/engine/input/` | InputState, axis/button mapping, gamepad |
| UI system | `crates/gearx/src/engine/ui/` | UiPanel, UiButton, UiLabel, AppStateMachine |
| Tilemap | `crates/gearx/src/engine/content/tilemap/` | Tile, TileLayer, Tilemap, chunk, render |
| Text/font | `crates/gearx/src/engine/content/text/` + `font/` | TextComponent, font atlas |
| Audio | `crates/gearx/src/engine/audio/` | AudioManager, loader, handle, systems |
| Physics | `crates/gearx/src/engine/physics/` | Components, world, systems, schedule |
| Scene save/load | `crates/gearx/src/engine/scene/` | Save, load, migrate, types |
| Resource mgmt | `crates/gearx/src/engine/resource.rs` | Caching, hot-reload via notify |
| **Kernel: Module trait** | `crates/gearx/src/engine/kernel/module.rs` | Module, ModuleRegistry, HostEnv |
| **Kernel: platform IPC** | `crates/gearx/src/engine/kernel/platform/ipc.rs` | IpcChannel trait, TcpLoopbackChannel |
| **Kernel: agent core** | `crates/gearx/src/engine/kernel/agent_core/` | LlmBackend, Tool, memory, cassette |
| **Agent runtime** | `crates/gearx/src/engine/modules/agent_runtime/` | AgentBundle, AgentState, DecisionTicket |
| **OpenAI backend** | `crates/gearx/src/engine/modules/openai_backend/` | Auth, Endpoint, Protocol, Retry, Transport |
| **Anthropic backend** | `crates/gearx/src/engine/modules/anthropic_backend/` | Auth, Endpoint, Protocol, backend |
| **EngineHost protocol** | `crates/gearx/src/engine/agent/dev/protocol.rs` | HostCommand/HostEvent, frame codec |
| **EngineHost server** | `crates/gearx/src/engine/agent/dev/server.rs` | HostState, serve(), dispatch() |
| **EngineHost client** | `crates/gearx/src/engine/agent/dev/client.rs` | EngineHostClient (typed, buffered) |
| **TUI app state** | `crates/gearx/src/engine/agent/dev/app.rs` | App, TranscriptEntry, pump |
| **TUI binary** | `crates/gearx/src/bin/gearx_tui/main.rs` | ratatui event loop, keymap, render |
| **Editor binary** | `crates/gearx/src/bin/gearx/main.rs` | egui-based editor |
| **Editor runtime** | `crates/gearx/src/engine/editor/` | EditorApp, EditorMode, Runtime |
| **WASM loader** | `crates/gearx/src/engine/modules/wasm_loader/` | Manifest, WasmInstance, WasmModule, Loader |
| **gRPC transport** | `crates/gearx/src/engine/agent/dev/grpc/` | tonic server/client skeleton (agent-grpc) |
| **SDK (WASM authoring)** | `crates/gearx-sdk/` | Builder, host bindings, manifest, macros |
| **SDK CLI** | `crates/gearx-sdk-cli/` | init, build, validate, install subcommands |
| **Examples** | `examples/` | asteroids, sprite-demo, audio-demo, etc. |
| Feature config | `crates/gearx/Cargo.toml` [features] | profiler, audio, physics, agent-*, editor |
| Shared kernel types | `crates/gearx-kernel-types/` | ModuleId, Permission, SemVer, WasmModuleManifest |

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
- `gearx-sdk` WASM modules: `#[tool]` macro exports Rust fn as C-ABI export; `manifest.toml` declares id/version/permissions/tools/deps; `build.rs` injects manifest as custom section via `gearx_sdk::builder`

## INSTRUCTION FILES
- **`crates/gearx/src/engine/AGENTS.md`** — engine module-specific guidance (ECS systems, render patterns, camera traits). Reference for engine internals.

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
- `schedule.add_systems(rotation_system)` registered in `demo/scene.rs`, not in engine core
- GPU adapter selection: `HighPerformance`, no fallback

## TESTING NOTES
- Feature flags gate module availability — tests for a specific module require that feature
- E2E test files live in `crates/gearx/tests/` (19 files covering audio, content, ecs, editor, engine integration, glTF, gRPC, input, physics, pool, render, scene, SDK, skill, slot, state_machine, UI, wasm)
- WASM E2E test (`crates/gearx/tests/wasm_e2e.rs`) builds minimal wasm from `wasm_encoder`, injects manifest, scans via `WasmModuleLoader`
- SDK tests: `cargo test -p gearx-sdk` (builder inject/read-back, manifest builder/parse)
- Kernel types tests: `cargo test -p gearx-kernel-types` (ModuleId, SemVer, Permission, WasmModuleManifest)
- Cassette fixtures for offline LLM tests in `tests/fixtures/cassettes/` (`.bin` gitignored)
- `assets/textures/` expected at runtime
- `tempfile` for WASM test temp directories
