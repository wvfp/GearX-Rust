# GearX

GearX 是一个用 Rust 编写的模块化游戏引擎：稳定的 `engine::kernel` + feature 门控的 `engine::modules::*`，以 2D 为主、3D 可扩展。引擎自带编辑器，Agent 是一等公民。

- **一个运行时，三个前端**：桌面窗口、编辑器视口、无头测试共享同一套 World / Schedule / 渲染调用（路线图 R1 起）。
- **场景是唯一真源**：编辑器、Play 模式与 Agent 的修改都走 Command + Scene API。
- **类型常驻，实现门控**：组件类型始终可用，第三方依赖放在 feature 之后。

## 工作区布局

| 路径 | 说明 |
|------|------|
| `crates/gearx` | 引擎主体：kernel、模块、渲染、ECS、编辑器 |
| `crates/gearx-kernel-types` | 无第三方依赖的公共类型（ModuleId、SemVer、Permission…） |
| `crates/gearx-sdk` / `gearx-sdk-macros` / `gearx-sdk-cli` | WASM 模块 SDK 与工具链 |
| `examples/` | 可运行示例（asteroids、精灵、音频、瓦片、文字、UI…） |
| `docs/ROADMAP.md` | 当前路线图与质量门禁 |
| `docs/superpowers/` | 设计与阶段计划（specs / plans） |
| `AGENTS.md` | 面向贡献者与 Agent 的项目约定与命令 |

## 环境要求

- Rust 1.95+（仓库通过 `rust-toolchain.toml` 固定 1.96.0，`cargo` 会自动安装）
- Windows 10/11（MSVC）或 Linux
- Linux 额外系统依赖：

```bash
sudo apt-get install -y pkg-config libxkbcommon-dev libwayland-dev \
  libx11-dev libudev-dev libasound2-dev
```

构建 `agent-grpc` 时需要 `protoc`：把仓库根目录的 `protoc\bin` 加入 `PATH`。

## 构建与运行

```bash
# 构建整个工作区
cargo build

# 启动编辑器（默认 feature = editor）
cargo run -p gearx --bin gearx

# 直接进入 Play 模式（跳过编辑器 chrome）
cargo run -p gearx --bin gearx -- --play path/to/scene.ron

# 开发期 Agent TUI（需要 agent-dev-tui feature）
cargo run -p gearx --features agent-dev-tui --bin gearx-tui
```

## 运行示例

```bash
cargo run -p asteroids --bin asteroids-demo
cargo run -p sprite-demo --bin sprite-demo
cargo run -p animated-sprite --bin animated-sprite
cargo run -p audio-demo --bin audio-demo          # 自动启用 gearx/audio
cargo run -p tilemap-demo --bin tilemap-demo
cargo run -p text-demo --bin text-demo
cargo run -p ui-demo --bin ui-demo
cargo run -p resizable-demo --bin resizable-demo
```

## 测试与质量门禁

```bash
# 默认配置（含 editor feature）
cargo test --workspace

# 最小引擎配置（不含编辑器）
cargo test -p gearx --no-default-features --features physics,audio

# 质量门禁（与 CI 一致）
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
```

当前基线（2026-12-03）：默认 workspace 200 passed / 3 ignored；无 editor 配置 159 passed。

## Feature 一览

| Feature | 默认 | 说明 |
|---------|------|------|
| `editor` | ✅ | egui / egui_dock 编辑器与 `gearx` 二进制 |
| `physics` | | rapier2d 2D 物理 |
| `audio` | | kira 音频 |
| `input-gamepad` | | gilrs 手柄输入 |
| `agent-module` / `agent-runtime` | | Agent 内核与运行时 |
| `agent-dev` / `agent-dev-tui` | | EngineHost IPC 与 `gearx-tui` |
| `agent-grpc` | | gRPC 传输（需要 protoc） |
| `agent-openai` / `agent-anthropic` | | LLM 后端 |
| `agent-wasm` | | WASM 模块加载器 |
| `profiler` | | wgpu 性能采集 |

## 已知限制

实例化贴图/批渲染与瓦片、文字、UI 的实例产出已完成；编辑器视口与示例的图集纹理上传随 R3 接入。以 [ROADMAP.md](docs/ROADMAP.md) §1 的审计表为准。
