# PROJECT KNOWLEDGE BASE

**Stack:** Rust 1.96（`rust-toolchain.toml` 固定）· wgpu 29.0.3 · winit 0.31.0-beta.2 · bevy_ecs / bevy_reflect 0.19.0-rc.2 · egui 0.34 · egui_dock 0.18 · glam 0.33 · tokio 1.52 · kira 0.12 · rapier2d 0.33 · wasmtime 45 · tonic 0.14

## OVERVIEW

现代模块化 Rust 游戏引擎（GearX-Pro C++ 的后继）。5-crate workspace：`gearx`（引擎 / 编辑器）、`gearx-kernel-types`、`gearx-sdk`、`gearx-sdk-macros`、`gearx-sdk-cli`，外加 8 个 example。稳定 **kernel**（`engine::kernel`，`#![deny(unsafe_code)]`）、热插拔 **modules**（`engine::modules::*`）、两个二进制：`gearx`（编辑器优先，`editor` feature）与 `gearx-tui`（`agent-dev-tui` feature）。Agent 是一等公民：游戏内 ECS Agent 与开发期 TUI Agent 共用 Tool / Backend / Memory。

## CRITICAL QUIRKS

- **protoc 路径**：`protoc\bin\protoc.exe`（项目根目录）。构建 `agent-grpc` 时必须把 `G:\Code\Rust-GearX\protoc\bin` 加入 PATH，否则 tonic-build 报 `PROTOC not found`。
- **编辑期与运行期是两个前端**：`editor/runtime.rs` 目前自建 winit / wgpu / egui 循环，尚未接入 `GearXEngine` 的 World；路线图 R1 起统一到 `EngineRuntime`。
- **`EngineHost` IPC wire format**：4 字节大端长度前缀的 JSON 帧，基于 `IpcChannel`；命令为 `HostCommand`，事件为 `HostEvent`（serde tag 形式 `{"type": "...", ...}`）。见 `src/engine/agent/dev/protocol.rs`。
- **Kernel/Modules split**：`engine::kernel` 只放稳定 trait，不依赖实现细节；`engine::modules::*` 放所有具体 `impl Module`，由 feature 门控。
- **`#![deny(unsafe_code)]` in `engine::kernel`**：不透明指针以 `usize` 地址保存，在运行时的 `unsafe` 块中还原。
- **Agent 状态机**：`Idle → Thinking → Acting → Cooldown`，由 `DecisionTicket` 控制，LLM 调用不阻塞主循环。
- **并发约定**：引擎侧用 `parking_lot::RwLock` + `dashmap::DashMap`；`tokio::sync::Mutex` 仅允许出现在 `engine::kernel::platform`（IPC 层）。
- **依赖线**：winit 仍处于 0.31 beta；bevy_ecs 停留在 0.19 rc。升级决策见 `docs/adr/ADR-001-dependency-stability.md`，不要随手 bump。

## COMMANDS

```bash
# Build
cargo build
cargo build --release                                      # LTO + strip

# 编辑器 / 运行
cargo run -p gearx --bin gearx                             # 打开编辑器
cargo run -p gearx --bin gearx -- --play scene.ron         # 直接 Play
cargo run -p asteroids --bin asteroids-demo                # example

# TUI — 连接 EngineHost（需要 agent-dev-tui）
cargo run -p gearx --features agent-dev-tui --bin gearx-tui -- --connect 127.0.0.1:PORT
$env:GEARX_ENGINE_HOST="127.0.0.1:PORT"; cargo run -p gearx --features agent-dev-tui --bin gearx-tui

# Tests
cargo test --workspace                                     # 默认（含 editor）
cargo test -p gearx --no-default-features --features physics,audio
cargo test -p gearx --features agent-wasm --test wasm_e2e
cargo test -p gearx --features agent-dev,agent-openai,agent-anthropic

# 质量门禁（CI 同款）
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
```

当前基线（2026-12-03）：默认 workspace 200 passed / 3 ignored；无 editor 配置 159 passed。

## STRUCTURE

```
Rust-GearX/
├── crates/
│   ├── gearx/
│   │   ├── src/engine/
│   │   │   ├── kernel/              # 稳定核心（#![deny(unsafe_code)]）
│   │   │   │   ├── module.rs        # Module trait, ModuleRegistry, HostEnv
│   │   │   │   ├── platform/        # ipc, path, app_data, tty
│   │   │   │   └── agent_core/      # LlmBackend, Tool, Message, memory, cassette
│   │   │   ├── modules/             # feature 门控的 impl Module
│   │   │   │   ├── agent_runtime/   # AgentBundle, DecisionTicket, Trigger
│   │   │   │   ├── openai_backend/  # OpenAI HTTP + retry + SSE
│   │   │   │   ├── anthropic_backend/
│   │   │   │   ├── wasm_loader/     # WASM 模块加载器
│   │   │   │   └── noop_module/     # 参考 / 测试模块
│   │   │   ├── agent/dev/           # EngineHost IPC + gRPC（dev 侧）
│   │   │   ├── render/              # wgpu 后端、精灵、图集、批处理、动画
│   │   │   ├── physics/             # rapier2d（physics feature）
│   │   │   ├── audio/               # kira（audio feature）
│   │   │   ├── content/             # tilemap / font / text
│   │   │   ├── ui/                  # UI 框架与状态机
│   │   │   ├── input/               # 输入状态与事件桥接
│   │   │   ├── scene/               # RON 场景序列化与迁移
│   │   │   ├── assets/              # 资源异步加载与项目配置
│   │   │   ├── runtime/             # EngineRuntime：帧阶段 / 固定步长 / 命令队列
│   │   │   ├── editor/              # 编辑器（app / mode / runtime）
│   │   │   ├── ecs/                 # 组件与通用系统
│   │   │   ├── camera.rs · core.rs · window.rs · config.rs · resource.rs
│   │   │   └── demo/                # Agent smoke test + EngineHost spawn
│   │   ├── src/bin/gearx/           # 编辑器二进制
│   │   ├── src/bin/gearx_tui/       # Agent TUI 二进制
│   │   ├── build.rs                 # 仅 agent-grpc 时编译 proto
│   │   ├── proto/ · shaders/
│   │   └── tests/                   # 19 个集成测试文件
│   ├── gearx-kernel-types/
│   ├── gearx-sdk/ · gearx-sdk-macros/ · gearx-sdk-cli/
├── examples/                        # 8 个示例 crate
├── docs/ROADMAP.md                  # 当前路线图 + 质量门禁
├── docs/superpowers/{specs,plans}/
└── .github/workflows/ci.yml
```

## WHERE TO LOOK

| Task | Location | Notes |
|------|----------|-------|
| 引擎初始化 / 主循环 | `crates/gearx/src/engine/core.rs` | `DesktopApp` 持有窗口 / 设备，驱动 `EngineRuntime` |
| 运行时 / 帧阶段 | `crates/gearx/src/engine/runtime/` | `EngineRuntime`、`FramePhase`、`EngineTime`、`CommandQueue` |
| GPU 后端 | `crates/gearx/src/engine/render/backend.rs` | `RenderBackend` |
| 2D 渲染 | `crates/gearx/src/engine/render/` | sprite_pipeline / batcher / atlas / animation |
| ECS 组件 | `crates/gearx/src/engine/ecs/` | Transform / Camera / Mesh / Velocity / Pool… |
| Kernel Module | `crates/gearx/src/engine/kernel/module.rs` | Module, ModuleId, HostEnv, ModuleRegistry |
| Agent core | `crates/gearx/src/engine/kernel/agent_core/` | Tool / Backend / Memory / Prompt |
| EngineHost | `crates/gearx/src/engine/agent/dev/` | protocol / server / client / TUI app / grpc |
| 编辑器 | `crates/gearx/src/engine/editor/` | app / mode / runtime（winit + egui 桥接） |
| WASM 加载器 | `crates/gearx/src/engine/modules/wasm_loader/` | manifest（CBOR）+ 实例 |
| 场景序列化 | `crates/gearx/src/engine/scene/` | types / save / load / migrator |
| 新增 feature | `crates/gearx/Cargo.toml` `[features]` | 记得在 README / AGENTS 同步 |

## CONVENTIONS

- `anyhow::Result` 用于可失败函数；库错误用 `thiserror`
- `tracing` 结构化日志（`gearx::*`；默认过滤 `wgpu_hal=OFF`）
- GPU 数据结构用 `bytemuck::Pod + Zeroable`（`#[repr(C)]`）
- `pollster::block_on` 做 wgpu 异步初始化（渲染路径不用 tokio）
- `PipelineBuilder` / `BindGroupBuilder` 构建器模式
- bevy ECS `Schedule` + `add_systems` 注册系统
- `GearXEngine` 拥有 World + Schedule；帧回调接收 `&mut GearXEngine` + dt
- 引擎 ECS 组件提供 `Default`，spawn 不强制字段
- **LLM 四轴分解**：`Protocol × Endpoint × Auth × Framing`
- `OpenAIAuth::from_env_or` / `AuthOptions.bearer(options, "OPENAI_API_KEY")` 环境回退
- 录制 cassette（`cassette.rs` + `ReplayTransport`）用于离线 LLM 测试

## ANTI-PATTERNS (THIS PROJECT)

- 除不可避免的 wgpu surface 创建与平台 IPC shim 外，不新增 `unsafe`；新增必须带 `// SAFETY:` 注释
- `engine::kernel` 内禁止 `unsafe impl Send/Sync` — 用 `usize` 地址
- 不做类型擦除 — 全程 Rust 强类型
- 引擎核心不写 ECS query — 由 `run()` 回调负责访问 World
- `schedule.add_systems(rotation_system)` 在 example 中注册，不写进引擎核心
- GPU adapter 选择 `HighPerformance`，无回退

## TESTING NOTES

- 集成测试在 `crates/gearx/tests/`；`editor_e2e.rs` 仅在 `editor` feature 下编译
- feature 门控的集成测试文件以 `#![cfg(feature = "...")]` 开头（audio / physics / wasm / grpc / sdk）
- WASM E2E 用 `wasm_encoder` 构造最小 wasm 并注入 manifest
- cassette fixtures 在 `tests/fixtures/cassettes/`（`.bin` 被 gitignore）
- `tempfile` 用于 WASM / 文件相关测试

## ROADMAP

当前路线图见 [docs/ROADMAP.md](docs/ROADMAP.md)。旧的 `docs/superpowers/plans/2026-06-10-full-engine-roadmap.md` 在 M3 之后由它接替。

| 阶段 | 状态 | 说明 |
|------|------|------|
| M1 / M2 / E1.1–E1.2 | ✅ | 输入、场景、Asteroids、ECS 组件、物理、音频、渲染增强、内容、UI、编辑器壳 |
| R0 | ✅ | 止血与基线：测试、CI、文档、依赖决策 |
| R1 | ✅ | `EngineRuntime`、帧阶段、固定步长、Module 接入运行时 |
| R2 | ✅ 核心 | 实例化贴图、按图集批渲染、瓦片 / 文字 / UI 统一实例、`ViewportTarget`；编辑器视口随 R3 |
| R3–R5 | ✅ | 编辑器 E1.3–E1.11、资源管线、Agent 融合 |
| R7–R8+ | 🔲 | 跨平台与打包、网络 / 性能 / 生态 |
