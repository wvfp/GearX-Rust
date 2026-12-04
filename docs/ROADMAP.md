# GearX 引擎设计优化与实现路线

> 基线：`main` @ `ec863d0`，审计日期 2026-12-03
> 取代 `docs/superpowers/plans/2026-06-10-full-engine-roadmap.md` 中 M3 之后的部分；M1 / M2 / E1.1–E1.2 视为已交付
> 配套：[编辑器设计](superpowers/specs/2026-06-10-in-engine-editor-with-agent-design.md) · [2D 引擎设计](superpowers/specs/2026-06-10-complete-2d-engine-design.md) · [编辑器计划 E1](superpowers/plans/2026-06-10-editor-e1.md)

## 目录

0. [设计哲学与期望形态](#0-设计哲学与期望形态)
1. [现状审计](#1-现状审计)
2. [设计优化（目标架构）](#2-设计优化目标架构)
3. [路线总览](#3-路线总览)
4. [阶段详细计划](#4-阶段详细计划)
5. [待定决策（ADR）](#5-待定决策adr)
6. [风险登记](#6-风险登记)
7. [质量门禁](#7-质量门禁)
8. [现有文档的处理](#8-现有文档的处理)

---

## 0. 设计哲学与期望形态

### 0.1 设计哲学

| # | 原则 | 含义 | 对应当前缺口 |
|---|------|------|-------------|
| 1 | **一个运行时，三个前端** | 游戏循环、编辑器、无头测试都驱动同一个 `EngineRuntime`；窗口与 GPU 设备只由最外层前端持有 | 编辑器另起一套 winit / wgpu 循环，游戏场景进不了编辑器 |
| 2 | **内核零 unsafe，模块承载功能** | kernel 只放 trait；渲染 / 物理 / 音频 / 内容都是 `impl Module`，`ModuleRegistry` 决定装了什么 | 子系统是裸 feature 代码，Module 系统与运行时脱节 |
| 3 | **类型常驻，实现门控** | 组件类型永远存在，第三方依赖只在 feature 后出现（沿用现有约定） | 已遵守，继续 |
| 4 | **可演示才算完成** | 每个阶段的退出标准是用户能看到、能操作的东西 | M2 的"完成"包含多处 stub |
| 5 | **场景是唯一真源** | 编辑态、Play 态、Agent 的修改全部经过 Command + Scene API | Agent 工具不触碰真实 World |
| 6 | **Agent 是一等公民** | 开发期 Agent 与运行期 Agent 共用 Tool / Backend / Memory；工具即命令 | 两个 Agent 入口各自独立 |
| 7 | **稳定依赖线** | 不在 beta / rc 依赖上堆功能；升级要有独立提交和 ADR | winit 0.31-beta、bevy_ecs 0.19-rc |

### 0.2 期望形态

**最终形态**：Windows / Linux / Android 可运行；单一 `gearx` 二进制打开即编辑器，F5 进入 Play；开发者用 RON 场景 + Rust 系统 + WASM 模块做以 2D 为主、3D 可用的中小型游戏；Agent 面板能查询和修改场景，所有写操作可撤销；无头模式下整套引擎可以在 CI 里跑测试。

| 阶段 | 用户可见 | 开发者可见 |
|------|---------|-----------|
| R0 | 编辑器能开、能退出 | `cargo test --workspace` 绿灯，CI 双平台 |
| R1 | 无 | 一个无窗口的 `EngineRuntime`，测试可驱动完整帧 |
| R2 | 编辑器视口里出现真实场景，精灵有贴图 | 一条批渲染路径承载精灵 / 瓦片 / 文字 / UI |
| R3 | 五区布局、Hierarchy / Inspector / 资源浏览器、Play / Stop 还原 | 编辑器 E1.3–E1.11 交付 |
| R4 | 资源异步加载、热重载、瓦片 / 精灵子编辑器 | 资源管线与内容工具 |
| R5 | Agent 面板改场景、ECS Agent 在 Play 中行动 | 工具即命令，撤销覆盖 Agent 操作 |
| R6 | 3D 相机路径、glTF 带材质显示 | 3D 管线 feature 门控 |
| R7 | Android 真机运行、桌面安装包 | 交叉编译进 CI |
| R8+ | 多人、性能、文档生态 | 沿用原路线 M5–M8 |

---

## 1. 现状审计

### 1.1 快照

| 项 | 现状 |
|----|------|
| 工作区 | `gearx` · `gearx-kernel-types` · `gearx-sdk` · `gearx-sdk-macros` · `gearx-sdk-cli` + 8 个 example |
| 规模 | 约 2 万行 Rust（引擎 ≈ 14k，测试 ≈ 2.4k，example ≈ 2k，SDK ≈ 1.3k） |
| 关键依赖 | wgpu 29.0.3 · winit 0.31.0-beta.2 · bevy_ecs / bevy_reflect 0.19.0-rc.2 · egui 0.34 · rapier2d 0.33 · kira 0.12 · wasmtime 45 · tonic 0.14 |
| 二进制 | `gearx`（editor，默认 feature）、`gearx-tui`（agent-dev-tui） |
| 测试 | 见 §1.4 |
| 工程化 | 无 CI；README 空白；AGENTS.md 与代码不一致；edition 2021，`rust-toolchain.toml` 的 `edition` 键不被 cargo 识别 |

### 1.2 能力矩阵

| 领域 | 状态 | 说明 |
|------|------|------|
| Kernel / Module / SDK | ✅ 可用 | Module 只注册 Tool / Backend / Prompt；WASM loader 与 SDK 工具链有 e2e |
| Agent 运行时与后端 | ✅ 可用 | AgentBundle / DecisionTicket / OpenAI / Anthropic / cassette 回放 |
| EngineHost（TCP / gRPC）+ TUI | ✅ 可用 | dev 侧 Agent 会话 |
| 输入 | ✅ 可用 | 键鼠 + 可选手柄；编辑器里另有一份手写的 egui 事件桥接 |
| 场景 | ⚠️ | RON + 迁移链；只覆盖 8 个组件，Sprite / Animation / StateMachine 不可序列化 |
| 2D 物理 | ⚠️ | 独立 `physics_schedule()`，游戏需要自己再跑一个 Schedule |
| 音频 | ⚠️ | 2D 播放可用；热重载未接 |
| 渲染 | ⚠️ | 只有纯色精灵上屏；贴图精灵被跳过；每精灵一次 draw |
| 瓦片 / 文字 / UI | ⚠️ | 数据层与 CPU 逻辑完整；GPU 绘制为 stub 或极简 |
| 资源管线 | ✅ R4 | `AssetServer` 异步加载 / 状态机 / 事件 / 热重载；`project.gearx` 项目约定 |
| 编辑器 | ✅ R5 | 五区布局、Play 克隆、撤销重做、Agent 面板（`EngineHostCore` / 写确认 / 截图）、Play 模式 ECS Agent、四个资产子编辑器 |
| 3D / 跨平台 / 网络 / 性能工具 | ❌ | |

### 1.3 问题清单

**P0 阻塞**

| ID | 问题 | 位置 |
|----|------|------|
| P0-1 | ~~测试矩阵被卡住：默认 feature 下 `KeyCode::Numlock` 在 winit 0.31 中不存在；关闭 editor 时 `tests/editor_e2e.rs` 又没有 feature 门控。两种配置都无法编译测试~~ **R0 已修复**（`NumLock` + `#![cfg(feature = "editor")]`） | `crates/gearx/src/engine/editor/runtime.rs`、`crates/gearx/tests/editor_e2e.rs` |
| P0-2 | 编辑器与引擎仍是两个前端：`EditorHandler` 自建窗口 / 设备 / 事件循环，但已持有 `EngineRuntime` 并通过 R2 管线渲染视口（E1.3–E1.11）；窗口与设备尚未由 `RenderBackend`/`DesktopApp` 统一持有（D1 后续） | `editor/runtime.rs` |
| P0-3 | ~~`GearXEngine::run` 同时拥有窗口、事件循环、World 和渲染，无法在无窗口环境运行；ESC 退出写死在内核~~ **R1 已修复**（`EngineRuntime` + `DesktopApp`，ESC 由应用层处理） | `core.rs` |
| P0-4 | ~~Module 系统未接入运行时：`HostEnv.world_seed` 占位，运行时子系统不是 Module~~ **R1 已修复**（`Module::register` + `RuntimeBuilder` + `HostEnv.world`） | `kernel/module.rs`、`runtime/` |

**P1 功能断链**

| ID | 问题 | 位置 |
|----|------|------|
| P1-1 | ~~贴图精灵不绘制；每精灵一次 `write_buffer` + draw，批处理器只分桶不合并~~ **R2 已修复**（实例化 + 图集 bind group；1000 精灵合并为图集数 draw） | `render/sprite_pipeline.rs`、`render/batcher.rs` |
| P1-2 | ~~UI 渲染器只计数；瓦片与文字渲染未走同一管线~~ **R2 已修复**（瓦片 / 文字 / UI 均产出 `SpriteInstance`；编辑器与 demo 上屏留待 R3） | `ui/render.rs`、`content/*/render.rs` |
| P1-3 | 场景序列化是封闭枚举，新增组件必须改枚举；与 Inspector 依赖的 bevy_reflect 并存两套 | `scene/types.rs:50-59` |
| P1-4 | ~~物理 Schedule 与主 Schedule 分离，固定步长由资源累加器驱动，没有统一的帧阶段~~ **R1 已修复**（`PhysicsModule` 注册进 `FixedUpdate`，由 runtime 统一累加） | `physics/schedule.rs`（legacy 入口保留） |
| P1-5 | ~~Agent 的 `HostState` 不持有 World，12 个编辑器工具尚无落点；ECS Agent 只在 demo 用 MockBackend~~ **R5 已修复**（`EngineHostCore` + 14 工具 + Play 模式 `PlayAgent`） | `engine/editor/agent/host.rs`、`engine/editor/play_agent.rs` |
| P1-6 | ~~输入状态在 `GearXEngine.input_state` 与 ECS 资源间每帧 clone；编辑器另有一套 egui 桥接~~ **R1 已修复**（事件直接写入 ECS `InputState`，帧末清边沿） | `input/bridge.rs`、`core.rs` |

**P2 工程化**

| ID | 问题 |
|----|------|
| P2-1 | winit 0.31 beta 与 bevy_ecs 0.19 rc 作为基线 |
| P2-2 | 无 CI、README 空白、AGENTS.md 过时（版本、路径、二进制名、测试数） |
| P2-3 | 编辑器 E1 计划复选框全部未勾选，与提交记录不符 |
| P2-4 | edition 2021；`rust-version = "1.81"` 与实际依赖要求不符 |

### 1.4 本次验证记录

审计时（R0 前，2026-12-03）：

| 命令 | 结果 |
|------|------|
| `cargo check -p gearx --features editor` | 通过 |
| `cargo test --workspace`（默认 feature 含 editor） | 编译失败（P0-1） |
| `cargo test -p gearx --no-default-features --features physics,audio` | 编译失败：`tests/editor_e2e.rs` 没有 feature 门控（P0-1） |
| `cargo test -p gearx --lib --no-default-features --features physics,audio` | 82 通过 |
| `cargo test -p gearx-kernel-types -p gearx-sdk -p gearx-sdk-cli` | 11 + 6 通过 |

R0 完成后（2026-12-03）：

| 命令 | 结果 |
|------|------|
| `cargo test --workspace` | **183 通过 / 3 ignored / 0 失败**（44 个测试目标） |
| `cargo test -p gearx --no-default-features --features physics,audio` | **142 通过 / 2 ignored / 0 失败** |
| `cargo clippy --workspace --all-targets -- -D warnings` | 通过 |
| `cargo fmt --all -- --check` | 通过（基线已统一格式） |

R1 完成后（2026-12-03）：

| 命令 | 结果 |
|------|------|
| `cargo test --workspace` | **193 通过 / 3 ignored / 0 失败** |
| `cargo test -p gearx --no-default-features --features physics,audio` | **152 通过 / 2 ignored / 0 失败** |
| `cargo test -p gearx --features agent-module,physics,audio` | **231 通过 / 0 失败**（含 runtime e2e） |
| `cargo clippy --workspace --all-targets -- -D warnings` | 通过 |
| `cargo clippy -p gearx --all-targets --features agent-module,physics,audio -- -D warnings` | 通过 |

R2 完成后（2026-12-03）：

| 命令 | 结果 |
|------|------|
| `cargo test --workspace` | **200 通过 / 3 ignored / 0 失败** |
| `cargo test -p gearx --no-default-features --features physics,audio` | **159 通过 / 0 失败** |
| `cargo test -p gearx --features agent-module,physics,audio` | **238 通过 / 0 失败** |
| `cargo clippy --workspace --all-targets -- -D warnings` | 通过 |
| `cargo fmt --all -- --check` | 通过 |

R3（E1.3–E1.11）完成后（2026-12-04）：

| 命令 | 结果 |
|------|------|
| `cargo test --workspace` | **297 通过 / 3 ignored / 0 失败** |
| `cargo test -p gearx --no-default-features --features physics,audio` | **161 通过 / 2 ignored / 0 失败** |
| `cargo test -p gearx --features agent-module,physics,audio` | **335 通过 / 2 ignored / 0 失败** |
| `cargo clippy --workspace --all-targets -- -D warnings` | 通过 |
| `cargo fmt --all -- --check` | 通过 |

> E1.10 采用 **editor-local 同步工具层**（`engine/editor/agent`）：不修改 `agent/dev`、不要求 `agent-module`；12 个工具全部经 `CommandStack`，默认 `RuleBasedBackend` 离线可用。E1.11 交付 Select/Move 视口工具与 sprite / animation / tilemap / font 四个资产子编辑器。真实 LLM 适配尚未开始。

R4（资源与内容管线）完成后（2026-12-04）：

| 命令 | 结果 |
|------|------|
| `cargo test --workspace` | **312 通过 / 4 ignored / 0 失败** |
| `cargo test -p gearx --no-default-features --features physics,audio` | **173 通过 / 2 ignored / 0 失败** |
| `cargo test -p gearx --features agent-module,physics,audio` | **350 通过 / 2 ignored / 0 失败** |
| `cargo clippy --workspace --all-targets -- -D warnings` | 通过 |
| `cargo fmt --all -- --check` | 通过 |

> R4 新增 `engine::assets::AssetServer`（后台线程加载 + `Loading/Loaded/Failed` 状态机 + `Loaded/Failed/Changed` 事件 + `notify` 热重载）与 `ProjectConfig`（`project.gearx` RON，向上发现，`assets/` 与 `scenes/` 路径解析）。编辑器资产根目录与 `--play` 场景按项目解析，场景与音频变更可热重载；新增的 watcher 集成测试按平台差异标记 `#[ignore]`。

R5（Agent 融合）完成后（2026-12-04）：

| 命令 | 结果 |
|------|------|
| `cargo test --workspace` | **332 通过 / 4 ignored / 0 失败** |
| `cargo test -p gearx --no-default-features --features physics,audio` | **173 通过 / 3 ignored / 0 失败** |
| `cargo test -p gearx --features agent-module,physics,audio` | **370 通过 / 3 ignored / 0 失败** |
| `cargo clippy --workspace --all-targets -- -D warnings` | 通过 |
| `cargo clippy -p gearx --all-targets --features agent-module,physics,audio -- -D warnings` | 通过 |
| `cargo fmt --all -- --check` | 通过 |

> R5 新增编辑器内 `EngineHostCore`（backend + `Arc<EditorToolRegistry>` + 待确认队列 + 白名单）：工具 12 → 14（`take_screenshot` / `run_play_mode`），写工具全部经 `CommandStack` 且面板内联 Confirm/Cancel；截图回读视口离屏纹理写 PNG；Play 模式 `PlayAgent` 复用同一注册表，在临时世界中按白名单 AutoApprove 行动。`Command` trait 增加 `Sync`，使 `CommandStack` 可作为 ECS 资源。新增 20 个测试；无新增 `#[ignore]`。

---

## 2. 设计优化（目标架构）

### 2.1 目标分层

```
┌─────────────────────────────────────────────────────────────┐
│  前端 (拥有窗口 / 设备 / 事件循环)                              │
│  DesktopApp(winit)   EditorShell(egui)   Headless(CI/测试)   │
└──────────────┬──────────────────────────────────────────────┘
               │ 每帧驱动
┌──────────────▼──────────────────────────────────────────────┐
│  EngineRuntime (无窗口)                                       │
│  World · ScheduleLabels · FixedStep · EngineTime · Input     │
│  render_to(&TextureView) · CommandQueue                      │
└──────────────┬──────────────────────────────────────────────┘
               │ install
┌──────────────▼──────────────────────────────────────────────┐
│  Modules (impl Module, feature 门控)                         │
│  render_2d · render_3d · physics · audio · content · ui      │
│  agent_runtime · wasm_loader · …                             │
└──────────────┬──────────────────────────────────────────────┘
               │ 只依赖
┌──────────────▼──────────────────────────────────────────────┐
│  Kernel (deny(unsafe_code))  Module trait · HostEnv · IPC    │
│  agent_core (Tool / Backend / Memory / Prompt)               │
└─────────────────────────────────────────────────────────────┘
```

### 2.2 八项设计变更

| ID | 变更 | 要点 | 解决 |
|----|------|------|------|
| D1 | 抽出 `EngineRuntime` | 把 `core.rs` 里的 World / Schedule / Time / Input / 渲染调用移入无窗口结构；`render_to` 接收任一 `TextureView`，编辑器视口和桌面窗口只是不同的目标 | P0-2 P0-3 |
| D2 | 帧阶段化 | 用 `ScheduleLabel` 定义 `Input → PreUpdate → FixedUpdate → Update → PostUpdate → Extract → Render`；物理并入 `FixedUpdate`，固定步长由运行时统一管理；ESC 退出变成应用层策略 | P1-4 |
| D3 | Module 接入运行时 | `Module` 增加 `register(&self, rt: &mut RuntimeBuilder)`，可添加系统、资源、加载器；`HostEnv` 提供 `&mut World` 替代 `world_seed`；`render_2d` 等内置模块改为 `impl Module`，`ModuleRegistry` 真正决定启用项 | P0-4 |
| D4 | Agent ↔ 运行时桥 | 进程内 `EngineHostCore` 持有运行时句柄；所有编辑工具生成 `Command` 进入 `CommandStack`；Play 模式的 ECS Agent 复用同一个 `ToolRegistry` | P1-5 |
| D5 | 统一 2D 渲染管线 | extract（World → 实例列表）→ prepare（写入实例缓冲）→ queue（按图集 / 材质分批，instanced draw）；精灵、瓦片、文字、UI 都产出同一种实例；相机统一读 `CameraComponent` | P1-1 P1-2 |
| D6 | 场景序列化改为注册表驱动 | 以 bevy_reflect 的 `TypeRegistry` 为单一来源，序列化走反射；`ComponentEntry` 退役，迁移链保留 | P1-3 |
| D7 | 平台层 | `platform::desktop`（winit）、`platform::android` 后续；编辑器只在桌面平台编译；`AssetServer` 以 `FileSystem` trait 读桌面目录或 APK | 跨平台前置 |
| D8 | 依赖稳定化 | 优先回到 winit / bevy_ecs 的稳定版本；若必须留在 beta / rc，写成 ADR 并锁定升级窗口 | P2-1 |

### 2.3 不改变的约定

- `engine::kernel` 继续 `#![deny(unsafe_code)]`
- feature 门控与"类型常驻、实现门控"沿用
- 编辑器优先、Agent 面板为主面板的布局沿用 E1 设计
- RON 作为场景格式，`SceneMigrator` 链式迁移沿用

---

## 3. 路线总览

| 阶段 | 名称 | 目标 | 预估 | 依赖 |
|------|------|------|------|------|
| R0 | 止血与基线 | 修复测试、CI、文档同步、依赖决策 | 2–3 人日 | — |
| R1 | 运行时统一 | `EngineRuntime`、帧阶段、Module 接入 | 8–10 人日 | R0 |
| R2 | 渲染闭环 | 贴图精灵、批渲染、视口 RTT、UI / 瓦片 / 文字上屏 | 8–10 人日 | R1 |
| R3 | 编辑器 E1.3–E1.11 | 五区布局到 Agent 面板，按既有计划执行 | 15–20 人日 | R2 |
| R4 | 资源与内容管线 | 异步加载、热重载、子编辑器、项目文件布局 | 6–8 人日 | R3 |
| R5 | Agent 融合 | 工具即命令、ECS Agent 入 Play、截图 / 运行工具 | 6–8 人日 | R3 |
| R6 | 3D 路径 | 透视相机管线、glTF 材质、基础光照 | 8–10 人日 | R2 |
| R7 | 跨平台与打包 | Android 真机、桌面安装包、交叉编译 CI | 8–12 人日 | R4 |
| R8+ | 网络 / 性能 / 生态 | 沿用原路线 M5–M8 | 按需 | R5 |

工作量按单人有效开发时间估算，仅用于相对比较。

```
R0 ─► R1 ─► R2 ─► R3 ─► R4 ─► R7
             │      ├─► R5
             └─► R6
```

---

## 4. 阶段详细计划

### R0 止血与基线

> **状态：✅ 2026-12-03 完成。** 两种测试配置绿灯，CI 已建立，README / AGENTS 已同步，ADR-001 已落地。

| 任务 | 验收 |
|------|------|
| 修复 `Numlock` 测试；给 `editor_e2e.rs` 加 `#![cfg(feature = "editor")]`；核对默认 workspace 测试数并记录 | `cargo test --workspace` 与 `--no-default-features` 两种配置均绿灯 |
| 新建 CI：Windows + Ubuntu，fmt → clippy → test | PR 必过 |
| README：定位、构建、运行编辑器、运行 example、测试命令 | 新环境按 README 可启动 |
| 同步 AGENTS.md：依赖版本、`crates/gearx/src/engine` 路径、`gearx` 二进制名、测试命令 | 与代码一致 |
| 依赖决策：评估 winit 0.31-beta / bevy_ecs 0.19-rc 回到稳定版的成本，产出 ADR-001 | 升级分支或 ADR 落地 |
| 更新 E1 计划复选框；原路线图文首标注"由本文接替" | 文档与提交记录一致 |

### R1 运行时统一

> **状态：✅ 2026-12-03 完成。** `EngineRuntime` 无窗口驱动完整帧；`DesktopApp` 只持有窗口 / 设备并翻译事件；物理进入 `FixedUpdate`；输入直写 ECS 资源；`Module::register` 与 `HostEnv.world` 落地。内置模块（render_2d / physics / audio）已注册；由 `ModuleRegistry` 全量选择启用项留待 R5 与 Agent 工具注册合并。

| 任务 | 涉及 | 验收 |
|------|------|------|
| 新建 `EngineRuntime`：World、`ScheduleLabel` 集合、`EngineTime`、`InputState`、`CommandQueue`、`render_to(view)` | `engine/runtime/` | 无窗口测试：驱动 3 帧，断言各阶段执行顺序 |
| `GearXEngine::run` 改为 `DesktopApp`，只做事件翻译、窗口与设备持有、每帧调用 runtime | `core.rs` | example 行为不变；ESC 由应用层处理 |
| 物理并入 `FixedUpdate`，固定步长由 runtime 管理 | `physics/schedule.rs` | 物理 e2e 继续通过 |
| `Module::register(&RuntimeBuilder)`；`HostEnv.world: &mut World`；`render_2d` / `physics` / `audio` / `content` 改为 `impl Module` | `kernel/module.rs`、`modules/` | `ModuleRegistry` 决定启用哪些子系统；WASM 模块可注册 Tool 并作用于 World |
| 输入：去掉每帧 clone，改为运行时直接写入 ECS 资源 | `core.rs`、`input/bridge.rs` | 输入 e2e 通过 |

### R2 渲染闭环

> **状态：✅ 核心完成（2026-12-03）。** 实例化贴图管线、按图集分桶、瓦片 / 文字 / UI 统一实例、相机统一读 `CameraComponent`、离屏 `ViewportTarget` 已落地。**未完成的部分**：example 尚未做图集纹理上传（贴图 demo 需真实 atlas GPU 数据）；编辑器 egui 视口显示依赖 R3/E1.4 的 `render_to` 接入。

| 任务 | 验收 |
|------|------|
| 贴图精灵上屏：图集纹理 BindGroup、UV、翻转 | `animated-sprite` 显示贴图动画 |
| 实例化批渲染：按图集分桶，一次 `draw_indexed` 绘制整桶 | 1000 精灵 ≤ 图集数量次 draw |
| 瓦片、文字、UI 产出同一种实例，走同一管线 | `tilemap-demo` / `text-demo` / `ui-demo` 可见 |
| 相机统一：渲染读 `CameraComponent`，编辑器相机由 EditorOnly 实体提供 | 缩放、平移在 example 与编辑器一致 |
| 视口：runtime 渲染到纹理，egui 以图像显示 | 编辑器中央显示真实场景 |

### R3 编辑器 E1.3–E1.11

> **状态：✅ 2026-12-04 完成。** 五区布局、Hierarchy / Inspector / 资源浏览器、Play 克隆与还原、撤销重做、Agent 面板、Select/Move 工具与四个资产子编辑器均已交付。收尾补齐规格要求：`--play <scene>` 启动即加载 RON 场景并直接进入运行态；Play 模式隐藏全部编辑器 chrome（仅保留视口与 F5/Esc 提示），场景编辑输入只在 Editor 模式生效。

按 [editor-e1.md](superpowers/plans/2026-06-10-editor-e1.md) 执行，调整两处：E1.4 的视口改为直接使用 R2 的 `render_to`；E1.10 的工具改为生成 `Command`。退出标准不变：五区布局、Hierarchy / Inspector / 资源浏览器、Play 克隆与还原、撤销重做、Agent 面板、四个子编辑器。

### R4 资源与内容管线

> **状态：✅ 2026-12-04 完成。** `AssetServer` 提供异步加载、状态机与事件；`project.gearx`（RON）约定项目根、`assets/` 与 `scenes/`；编辑器按项目解析资产根目录与 `--play` 场景；场景 RON 与音频文件变更通过 `notify` 热重载。精灵 / 瓦片子编辑器已随 E1.11 落地。

`AssetServer`（异步、状态机、事件）、热重载接入音频与场景、项目目录约定（`project.gearx` + `scenes/` + `assets/`）、精灵与瓦片子编辑器落地。

### R5 Agent 融合

> **状态：✅ 2026-12-04 完成。** 编辑器内 `EngineHostCore` 统一 backend / 14 工具 / 待确认队列；写工具全部经 `CommandStack`，面板内联确认后才执行；`take_screenshot` 回读视口纹理写 PNG；`run_play_mode` 控制 start / pause / stop；Play 模式 `PlayAgent` 复用同一注册表，并在白名单范围内自动行动。

`EngineHostCore` 进程内持有 runtime；14 个编辑器工具全部走 `CommandStack`；Play 模式 ECS Agent 共用 `ToolRegistry`；新增 `take_screenshot` 与 `run_play_mode` 工具；写操作需确认。

### R6 3D 路径

`render-3d` feature：透视相机、glTF 网格与 PBR 材质、方向光 + 环境光；与 2D 共享后端与 extract / prepare 结构。

### R7 跨平台与打包

`platform::android`（android-activity、Vulkan、触摸）、APK 构建、Windows / Linux 打包脚本、wasm32 与 Android 的 `cargo check` 进 CI。

### R8+

沿用原路线图 M5（网络）、M6（性能工具）、M7（文档生态）、M8（component-model 升级）。

---

## 5. 待定决策（ADR）

| 编号 | 决策 | 倾向 |
|------|------|------|
| ADR-001 | winit / bevy_ecs 留在 beta / rc 还是回到稳定版 | **已决策**（[ADR-001](adr/ADR-001-dependency-stability.md)）：R0 锁定现状；bevy 0.20.1 作为 R1 后的独立升级提交；winit 等 0.31 正式版，调用收敛到 `platform::desktop` |
| ADR-002 | 帧循环由谁驱动 | 前端驱动 runtime，桌面与编辑器各自拥有事件循环 |
| ADR-003 | Module 注册接口形态 | `register(&RuntimeBuilder)`，不暴露全量 `&mut App` 级别的访问 |
| ADR-004 | 场景序列化来源 | bevy_reflect `TypeRegistry`，退役 `ComponentEntry` |
| ADR-005 | 编辑器与运行时的设备共享 | 编辑器持有设备，runtime 借用 |
| ADR-006 | 3D 管线是否独立 crate | 先 feature 门控，体积或编译时间成为问题再拆 |

## 6. 风险登记

| 风险 | 可能性 | 影响 | 应对 |
|------|--------|------|------|
| winit beta API 在正式版变动 | 高 | 高 | R0 决策；事件翻译集中在 `platform::desktop` |
| 编辑器接管窗口后 example 行为回归 | 中 | 中 | R1 保留 `DesktopApp` 并以 example 的 e2e 做回归 |
| 反射序列化与现有 RON 文件不兼容 | 中 | 中 | 迁移链加一版；保留旧格式读取一个 minor |
| Play World 克隆耗时 | 中 | 低 | 沿用 E1 设计的预算，后续做差量克隆 |
| 单人开发节奏 | 高 | 中 | 每阶段可停；R3 结束即为可用编辑器 |

## 7. 质量门禁

- 每次提交：`cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`
- 每阶段：更新本文档 §1；演示截图或录屏存入 `docs/evidence/R{n}/`；产出对应 ADR
- 新增 `unsafe` 必须带 `// SAFETY:` 注释；`engine::kernel` 继续禁止
- 性能预算（R2 起）：1000 精灵帧时间 ≤ 8 ms；编辑器启动到可操作 ≤ 2 s

## 8. 现有文档的处理

| 文档 | 处理 |
|------|------|
| `plans/2026-06-10-full-engine-roadmap.md` | ✅ 文首已标注"M1、M2 已交付，M3 起由 docs/ROADMAP.md 接替" |
| `plans/2026-06-10-editor-e1.md` | ✅ 勾选 E1.1–E1.11；E1.4、E1.10 按 R2 / R5 调整 |
| `specs/2026-06-10-complete-2d-engine-design.md` | ✅ 已标注实际为 stub 的验收项（贴图精灵、UI / 瓦片 / 文字渲染） |
| `AGENTS.md` | ✅ R0 已同步 |
