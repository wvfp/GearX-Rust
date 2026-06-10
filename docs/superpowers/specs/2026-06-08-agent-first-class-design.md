# Agent as First-Class Citizen of GearX-Pro

**Status:** Draft v0.1
**Date:** 2026-06-08
**Author:** Brainstorming session

## 1. 背景与目标

GearX-Pro 是用 Rust 编写的现代化模块化游戏引擎（wgpu 29.0.3 / winit 0.31.0-beta.2 / bevy_ecs 0.19.0-rc.2 / glam 0.33.1）。本设计将"大模型 Agent"提升为与 GPU 渲染器**对称的一等公民**：

- 渲染器把数据送进 GPU；Agent 把数据送进 LLM。
- 两者都是引擎的输出通道，都对上层透明。
- Agent **同时服务两类用户**：开发期的"游戏开发协作者"与运行期的"游戏世界操控者"。

### 1.1 核心目标

1. Agent 嵌入引擎的**开发工具链**：开发者可通过自然语言让 Agent 调用引擎工具改场景、写 shader、跑测试、热重载。
2. Agent 同时是**运行期 ECS 一等公民**：可作为 NPC / 操控者按状态机持续决策。
3. **全平台**：Windows / macOS / Linux / Android 行为一致；运行时 Agent、Dev Agent TUI、CLI 均在四平台可编、可运行。

### 1.2 非目标

- 不内建 LLM 推理（走远程 API 优先；本地推理留作后续 feature gate）。
- 不替代游戏开发者（Agent 是协作者，不是 autonomous game maker）。
- 不构建完整 in-engine editor（编辑器面板仅 Dev Agent TUI，不做完整 GUI）。

## 2. 设计原则

1. **共享内核 + 多宿主**：dev / runtime 共用 `engine::agent`；差异仅在 Tool 注册表与权限策略。
2. **Agent 是 ECS 一等公民**：与 `Transform` / `Camera` 同级，可被任意 system 读写。
3. **决策不阻塞主循环**：异步 ticket + 状态机 + Cooldown。
4. **工具沙箱一等**：所有引擎 API 暴露给 Agent 必须经过 `Tool` 抽象。
5. **平台抽象集中**：所有 `#[cfg(target_os = ...)]` 收敛到 `engine::platform` 子模块；业务代码不应出现平台条件编译。
6. **平台能力分级**：dev-time 工具（`cargo` / `fs` 写源码 / `scaffold`）只在该平台有能力时注册；运行时 Agent 在所有目标上注册同集合。
7. **模块化与可热拔插**：所有可装载能力（Tool / Backend / Memory / Perception 适配）以 `Module` 形式存在，运行时可 `install / uninstall / reload`；WASM 是 Native Module 之上的**适配层**（Plan 9 引入）。
8. **Linux 化分层**：极小稳定的 kernel + 全部功能模块化（编译期可裁剪 / 运行期可热拔）；类比 `vmlinux` + `*.ko`。

## 3. 架构总览

### 3.1 Linux 化分层

```
┌────────────────────────────────────────────────────────────────┐
│ Host Binaries                                                  │
│  gearx-demo  ·  gearx-agent tui  ·  gearx-agent run            │
│  (薄壳：读配置 → 启 kernel → 装载 modules → 跑主循环)         │
└────────────────────────────────────────────────────────────────┘
                              │ 装载
                              ▼
┌────────────────────────────────────────────────────────────────┐
│ KERNEL  (始终链接 / 零外部 crate 依赖 / 稳定 ABI)              │
│  engine::kernel     启动 / 主循环 / 调度                       │
│  engine::module     Module trait / HostEnv / ModuleRegistry    │
│                     ModuleManifest / 加载器                    │
│  engine::platform   ipc / path / process / tty / app_data      │
│  engine::agent::core  Tool / LlmBackend / Memory / Perception   │
│                       / Prompt / Error（**纯 trait，无实现**） │
└────────────────────────────────────────────────────────────────┘
              │                                    │
              ▼                                    ▼
┌──────────────────────────────┐  ┌──────────────────────────────┐
│ BUILT-IN MODULES             │  │ OPTIONAL MODULES             │
│ (默认静态链接进 binary)       │  │ (feature gate / 平台 cfg)    │
│  ├─ module: render_wgpu      │  │  ├─ agent-wasm → wasm_loader │
│  ├─ module: ecs_bevy         │  │  ├─ android → android_runtime│
│  ├─ module: camera           │  │  └─ ...                      │
│  ├─ module: resource         │  │                              │
│  ├─ module: agent_runtime    │  │                              │
│  ├─ module: file_long_term   │  │                              │
│  ├─ module: tui_frontend     │  │                              │
│  └─ module: grpc_transport   │  │                              │
└──────────────────────────────┘  └──────────────────────────────┘
              │
              ▼
┌────────────────────────────────────────────────────────────────┐
│ 第三方 crate (wgpu / winit / bevy_ecs / glam / tokio / reqwest)│
│ 视为 kernel 的"硬件驱动"——不重新实现，依赖即可                  │
└────────────────────────────────────────────────────────────────┘
```

**关键约束**：
- Kernel 只能依赖**纯 Rust 标准库**（必要时 `parking_lot` / `thiserror` / `serde` 等零外部服务 crate）
- 任何 module **不能**反向依赖 kernel 内部细节，只能通过 `HostEnv` 与 `Module` trait 暴露的接口
- Module 之间通过 `Module::install` 调用 `HostEnv.register_*` 通信，**不直接耦合**

*Android TUI 需配合 Termux 或同类 PTY 提供方使用（详见 §10.4）。

**平台能力矩阵**（v0.1）：

| 能力 | Windows | macOS | Linux | Android |
|------|---------|-------|-------|---------|
| 运行时 Agent（runtime）| ✅ | ✅ | ✅ | ✅ |
| ECS 决策循环 | ✅ | ✅ | ✅ | ✅ |
| 远程 LlmBackend | ✅ | ✅ | ✅ | ✅ |
| LongTermStore（文件）| ✅ | ✅ | ✅ | ✅（app 私有目录）|
| gRPC server（demo 暴露）| ✅ | ✅ | ✅ | ✅（`adb reverse`）|
| TUI 前端 | ✅ | ✅ | ✅ | ⚠ 需 Termux/PTY |
| CLI（`gearx-agent run`）| ✅ | ✅ | ✅ | ✅（无 PTY 时降级为 stdout）|
| `cargo` 子进程工具 | ✅ | ✅ | ✅ | ❌（设备无 cargo）|
| 写源码 / `scaffold` | ✅ | ✅ | ✅ | ❌（设备无源码）|
| `notify` 监听源码 | ✅ | ✅ | ✅ | ⚠（app 私有目录受限）|

### 3.2 模块地图（Linux 化分层）

```
src/
├── engine/
│   ├── kernel/                    # ⭐ KERNEL：极小稳定核心
│   │   ├── mod.rs                 # 启动 / 主循环 / 调度
│   │   ├── module.rs              # Module trait / HostEnv / ModuleRegistry / Manifest
│   │   ├── platform/              # 平台抽象（仅 kernel 用 cfg）
│   │   │   ├── mod.rs
│   │   │   ├── ipc.rs             # IpcChannel trait + TcpLoopbackChannel
│   │   │   ├── path.rs            # canonicalize / sandbox
│   │   │   ├── process.rs         # tokio::Command 封装
│   │   │   ├── app_data.rs        # 跨平台 app_data_dir()
│   │   │   ├── tty.rs             # is_tty() 探测
│   │   │   └── android/           # #[cfg(target_os = "android")]
│   │   └── agent_core/            # ⭐ Agent 纯 trait（无实现）
│   │       ├── mod.rs
│   │       ├── tool.rs            # Tool trait（仅 trait）
│   │       ├── backend.rs         # LlmBackend trait（仅 trait）
│   │       ├── memory.rs          # MemoryStore + LongTermStore trait
│   │       ├── perception.rs      # PerceptionSource trait
│   │       ├── prompt.rs          # 模板 trait
│   │       └── error.rs           # AgentError / LlmError
│   │
│   ├── modules/                   # 全部以 Module 形式存在
│   │   ├── mod.rs                 # Module 清单 + 注册帮助
│   │   │
│   │   ├── render_wgpu/           # BUILT-IN
│   │   │   ├── mod.rs             # struct RenderModule; impl Module
│   │   │   ├── backend.rs         # wgpu device / surface
│   │   │   ├── pipeline.rs
│   │   │   ├── buffer.rs
│   │   │   └── texture.rs
│   │   │
│   │   ├── ecs_bevy/              # BUILT-IN（包装 bevy_ecs）
│   │   │   ├── mod.rs
│   │   │   ├── components.rs      # Transform / Mesh / AgentBundle...
│   │   │   └── schedule.rs        # Schedule + 调度辅助
│   │   │
│   │   ├── camera/                # BUILT-IN
│   │   │   └── mod.rs             # PerspectiveCamera / OrthographicCamera
│   │   │
│   │   ├── resource/              # BUILT-IN（热重载）
│   │   │   └── mod.rs             # ResourceManager + notify
│   │   │
│   │   ├── agent_runtime/         # BUILT-IN（运行时 Agent）
│   │   │   ├── mod.rs
│   │   │   ├── bundle.rs          # AgentBundle（注册为 ecs_bevy 的 Component）
│   │   │   ├── state.rs           # AgentState
│   │   │   ├── trigger.rs         # DecisionTrigger
│   │   │   ├── systems.rs         # perceive / decide / dispatch
│   │   │   └── tools/             # MoveTo / Say / UseItem / QueryWorld
│   │   │
│   │   ├── file_long_term/        # BUILT-IN（长记忆）
│   │   │   └── mod.rs
│   │   │
│   │   ├── tui_frontend/          # BUILT-IN（dev 前端）
│   │   │   ├── mod.rs
│   │   │   ├── cli.rs             # clap: run / tui / repl
│   │   │   ├── host.rs            # DevHost
│   │   │   ├── tui.rs             # ratatui
│   │   │   └── tools/             # fs / cargo / scene / scaffold
│   │   │
│   │   ├── grpc_transport/        # BUILT-IN（dev↔demo）
│   │   │   ├── mod.rs
│   │   │   ├── proto/             # proto/gearx.proto
│   │   │   ├── server.rs          # demo 侧 server
│   │   │   └── client.rs          # dev 侧 client
│   │   │
│   │   ├── android_runtime/       # OPTIONAL（#[cfg(target_os = "android")])
│   │   │   ├── mod.rs             # struct AndroidModule
│   │   │   ├── activity.rs        # android-activity 集成
│   │   │   └── wakelock.rs
│   │   │
│   │   └── wasm_loader/           # OPTIONAL（feature = "agent-wasm"）
│   │       ├── mod.rs             # struct WasmLoaderModule
│   │       ├── engine.rs          # wasmtime::Engine
│   │       ├── linker.rs          # imports
│   │       ├── instance.rs
│   │       └── hot_reload.rs      # notify → unload/reload
│   │
│   └── ...
├── main.rs                        # gearx-demo 入口（薄壳）
├── bin/
│   └── agent.rs                   # gearx-agent 入口（薄壳）
├── modules/                       # 运行时可发现的 .wasm 模块目录
│   └── (运行时由用户/项目提供)
└── android/                       # cargo-apk 资源
    ├── AndroidManifest.xml
    ├── build.gradle
    └── res/...
```

## 4. 核心数据模型

### 4.1 Tool

```rust
pub trait Tool: Send + Sync + 'static {
    type Args: DeserializeOwned + Send;
    type Output: Serialize + Send;
    fn name(&self) -> &'static str;
    fn description(&self) -> &'static str;
    fn permission(&self) -> Permission;
    fn schema(&self) -> serde_json::Value;
    fn invoke(&self, ctx: ToolContext, args: Self::Args)
        -> Result<Self::Output, AgentError>;
}

pub struct ToolContext {
    pub world: UnsafeWorldCell,
    pub entity: Entity,
    pub policy: Arc<PermissionPolicy>,
    pub mem: Arc<MemoryStore>,
}

// 动态逃逸口（REPL / 脚本 / 临时工具）
impl ToolRegistry {
    pub fn register_fn<F, A, O>(&mut self, name: &'static str, desc: &'static str,
                                perm: Permission, schema: serde_json::Value, f: F)
    where F: Fn(&ToolContext, A) -> Result<O, AgentError> + Send + Sync + 'static,
          A: DeserializeOwned, O: Serialize;
}
```

### 4.2 Memory

```rust
pub struct MemoryStore {
    short: parking_lot::RwLock<VecDeque<MemoryEntry>>,   // 默认 32
    long: Arc<dyn LongTermStore>,                        // 默认 FileLongTerm
}

pub trait LongTermStore: Send + Sync {
    fn append(&self, agent: AgentId, entry: &MemoryEntry) -> Result<(), AgentError>;
    fn recall(&self, agent: AgentId, query: &str, k: usize)
        -> Result<Vec<MemoryEntry>, AgentError>;
}

pub struct FileLongTermStore { path: PathBuf }   // JSONL append-only
pub struct NoopLongTermStore;                    // 兜底

pub struct MemoryEntry {
    pub role: Role,                  // User | Assistant | Tool | System
    pub content: MessageContent,     // Text | ToolCall | ToolResult
    pub ts: Instant,
    pub tags: SmallVec<[String; 4]>,
}
```

### 4.3 Perception

```rust
pub trait PerceptionSource: Send + Sync {
    fn snapshot(&self, agent: Entity, world: &World) -> Perception;
}

pub struct Perception {
    pub agent_id: AgentId,
    pub position: Option<Vec3>,
    pub nearby_entities: Vec<EntitySnapshot>,
    pub recent_events: VecDeque<EventRecord>,
    pub world_summary: String,
}

// 运行时：EcsPerceptionSource（半径过滤 + 事件订阅）
// Dev 时：WorkspacePerceptionSource（项目结构 + git status + 引擎 schema）
```

### 4.4 AgentBundle 组件

```rust
#[derive(Bundle)]
pub struct AgentBundle {
    pub id: AgentId,
    pub persona: Persona,
    pub state: AgentState,
    pub trigger: DecisionTrigger,
    pub memory_link: MemoryHandle,
}

pub struct Persona {
    pub name: String,
    pub backstory: String,
    pub traits: SmallVec<[String; 8]>,
    pub system_prompt: String,
}
```

### 4.5 状态机（含 Disabled 软态）

```rust
pub enum AgentState {
    Idle,
    Thinking { ticket: Option<DecisionTicket> },
    Acting { tool: String, started: Instant },
    Cooldown { until: Instant },
    Disabled { reason: DisableReason, recoverable: bool },
}

pub enum DisableReason {
    AuthFailed(String),
    QuotaExceeded { resets_at: Instant },
    SuspendedByUser,
}
```

`is_disabled()` 谓词。`health_check_system` 在每个 AgentSet tick 检查 `Disabled { recoverable: true, reason: QuotaExceeded { resets_at } }`：当 `Instant::now() >= resets_at` 自动切回 `Idle`；`AuthFailed` 需用户手动恢复（CLI/TUI 命令 `gearx-agent resume <agent_id>` 通过 IPC 通知 demo）。

### 4.6 决策触发（轮询 + 事件）

```rust
#[derive(Component, Default)]
pub struct DecisionTrigger {
    pub interval: Duration,                // 默认 2.0s
    pub on_events: Vec<EventKind>,         // 触发立即重新评估
    pub cooldown_after_event: Duration,    // 默认 0.5s，防抖
}
```

### 4.7 异步 Ticket

```rust
pub struct DecisionTicket {
    pub id: TicketId,
    pub agent: Entity,
    pub requested_at: Instant,
    handle: tokio::sync::oneshot::Receiver<Result<LlmResponse, AgentError>>,
}
```

## 5. 数据流

### 5.1 Runtime 单次决策

```
[Engine Tick N] → AgentSet::Update
  ├─ perceive_system
  │     过滤：state==Idle && (cooldown.due || event_triggered)
  │     收集 Perception → 写组件
  ├─ decide_system
  │     拉 Persona + Memory + Perception
  │     构造 LlmRequest（messages、tools JSON-Schema）
  │     spawn tokio: backend.complete(req)
  │     写 DecisionTicket → state = Thinking
  └─ dispatch_system
        take ticket.handle.try_recv()
        ├─ Ok(Ok(resp))  → 解析 tool_calls → 顺序 invoke
        │     ├─ 成功 → 写 Memory(ToolResult) → state = Cooldown
        │     └─ 失败 → 写 Memory(ToolError) → 重试 1 次
        ├─ Ok(Err(e))   → 错误中间件（§6）→ 写 state
        └─ Pending      → 保持，下 tick 再来
```

### 5.2 Dev 单次任务

```
gearx-agent run "..." / gearx-agent tui
  └─ DevHost 启动
        ├─ 装配 ToolRegistry（dev::* 工具集）
        ├─ 装配 MemoryStore（FileLongTerm 默认）
        ├─ 装配 WorkspacePerception
        └─ submit(prompt)
              ├─ decide: spawn tokio → backend.complete
              ├─ dispatch: 工具 invoke
              │     ├─ fs/cargo 工具 → 通过 IpcChannel 通知 demo 进程
              │     └─ scene 工具 → 直接走 demo 的 gRPC service
              └─ 写 Memory → 输出给 TUI / stdout
```

### 5.3 gRPC 通道（dev ↔ demo）

默认 `127.0.0.1:0` TCP loopback。proto 描述：

```protobuf
service GearXD {
  rpc StreamEvents(Empty) returns (stream EngineEvent);  // demo → dev
  rpc ApplyPatch(Patch) returns (ApplyResult);           // dev → demo
  rpc ReloadModule(ModuleId) returns (ReloadAck);
}
```

dev 启动时连 `gearx-demo` 报告的端口；demo 集成 `gearx-grpc-server` 资源（feature gate）。

**Android 场景**：

```
[dev machine]                [USB / adb]                [Android device]
  gearx-agent tui  ──── adb reverse tcp:50051 tcp:50051 ────  gearx-demo
                          (loopback 桥接)                   (feature agent-runtime,agent-grpc)
```

- 开发者先在 PC 上 `adb reverse tcp:50051 tcp:50051`（一次性）
- 在设备上启动 `gearx-demo --features agent-runtime,agent-grpc`
- 在 PC 上 `gearx-agent tui --connect 127.0.0.1:50051` 即可像本机一样热重载
- `cargo` / `fs` 工具仍在 PC 端执行；patch 走 gRPC 推到设备 demo 的 `ApplyPatch`

## 6. 权限与错误处理

### 6.1 权限模型

```rust
pub enum Permission {
    ReadSource, WriteSource, Network,
    WorldRead, WorldWrite, ProcessExec,
}

pub struct PermissionPolicy {
    pub allow: HashSet<Permission>,
    pub workspace_root: Option<PathBuf>,
    pub max_tool_calls: u32,
}
```

| 宿主 | 默认 | CLI 覆盖 |
|------|------|----------|
| runtime | `WorldRead ∣ WorldWrite`，`max_tool_calls=8` | 不可配 |
| dev | 全部开，sandbox 到 workspace 根 | `--policy=strict\|developer\|unsafe` |

### 6.2 错误重试降级

| 错误 | 策略 |
|------|------|
| `LlmError::RateLimited` | 等待 `retry_after` 重试 1 次；失败 → Cooldown{2x} |
| `LlmError::Network` / `Server` | 立即重试 1 次；失败 → Cooldown{2x} |
| `LlmError::Auth` | 不可重试 → `Disabled{AuthFailed, recoverable:false}` |
| `LlmError::ContextOverflow` | 截断短期记忆 50% 再试 |
| `LlmError::Timeout`（>30s）| 丢弃 ticket → Idle |
| `AgentError::PolicyDenied` | 当作 ToolResult 回填 LLM，让它换工具 |
| `AgentError::Parse` | 视为 Tool 失败 |
| `AgentError::Tool` | 重试 1 次 → 写 Memory(ToolError) → Cooldown |

所有错误经 `tracing` 落 `gearx::agent` 目标，可重放。

## 7. 默认配置

```rust
pub struct AgentDefaults {
    pub decision_interval: Duration,    // 2.0s
    pub event_cooldown: Duration,       // 0.5s
    pub timeout: Duration,              // 30s
    pub max_retries: u32,               // 1
    pub short_memory: usize,            // 32
    pub max_tool_calls: u32,            // 8
    pub model: &'static str,            // "gpt-4o-mini"
}
```
通过 `AgentConfig` Resource 注入；CLI `--model` / `--interval` 覆盖。

## 8. Feature 与产物

```toml
[features]
# 共享内核（runtime + dev 都需要）
agent-core      = ["dep:tokio", "dep:reqwest", "dep:serde_json",
                   "dep:parking_lot", "dep:thiserror", "dep:anyhow",
                   "dep:smallvec", "dep:uuid", "dep:semver"]
# Module 抽象（Native Module trait + HostEnv + Registry）
agent-module    = ["agent-core"]
# gRPC 通道（dev↔demo 通信；runtime 单进程可不带）
agent-grpc      = ["dep:tonic", "dep:prost", "dep:bytes"]
# 运行时 Agent：装配 AgentBundle + AgentSet
agent-runtime   = ["agent-core", "agent-module", "dep:bevy_ecs"]
# Dev Agent 工具：fs/cargo/scene/scaffold + clap
agent-dev       = ["agent-core", "agent-grpc", "agent-module",
                   "dep:clap", "dep:notify", "dep:dunce",
                   "dep:walkdir", "dep:ignore"]
# TUI 前端
agent-dev-tui   = ["agent-dev", "dep:ratatui", "dep:crossterm"]
# WASM Module loader（Plan 9，v0.1 不开）
agent-wasm      = ["agent-module", "dep:wasmtime", "dep:wasmtime-component"]

[[bin]]
name = "gearx-demo"        # 默认 features = []
[[bin]]
name = "gearx-agent"       # 默认 features = ["agent-dev-tui"]

[target.'cfg(target_os = "android")'.dependencies]
# Android 原生依赖：winit 必须开启 android-activity
winit = { version = "0.30", features = ["android-activity"] }
android_logger = "0.14"
# gRPC 走 TCP loopback 即可，无需额外平台代码
```

**平台门控（`Cargo.toml` 片段）**：

```toml
# Dev tools 仅在非 Android 上编译
[target.'cfg(not(target_os = "android"))'.dependencies]
ratatui  = { version = "0.29", optional = true }
crossterm = { version = "0.28", optional = true }
clap     = { version = "4", optional = true }
notify   = { version = "7", optional = true }
dunce    = { version = "1", optional = true }
walkdir  = { version = "2", optional = true }
ignore   = { version = "0.4", optional = true }
```

```rust
// engine::agent::dev::mod.rs
#[cfg(not(target_os = "android"))]
pub mod cli;
#[cfg(not(target_os = "android"))]
pub mod host;
#[cfg(not(target_os = "android"))]
pub mod tui;
#[cfg(not(target_os = "android"))]
pub mod tools;
```

| 产物 | 命令 / 平台 | 体验 |
|------|-------------|------|
| `cargo run --bin gearx-demo --features agent-runtime` | Win/Mac/Linux | 现有 demo + 运行时 Agent |
| `cargo apk build --bin gearx-demo --features agent-runtime,agent-grpc` | Android | APK 内运行时 Agent + gRPC server |
| `cargo run --bin gearx-agent` | Win/Mac/Linux | TUI 默认前端 |
| `cargo run --bin gearx-agent --features agent-dev -- run "..."` | Win/Mac/Linux | CI/脚本 |
| `cargo build --bin gearx-agent --target aarch64-linux-android` | Android | CLI 二进制（设备上运行） |

## 9. Dev Agent TUI

ratatui + crossterm，三栏布局：

```
┌──────────────────────────────────────────────────────────────┐
│  GearX Agent  │  model: gpt-4o-mini  │  policy: developer   │  ← status
├──────────────────────────────────────┬───────────────────────┤
│  History & Output                    │  Diff                 │
│  ┌────────────────────────────────┐  │  src/demo.rs          │
│  │ > 加一个会跟随玩家的发光球     │  │  ...                  │
│  │ [thinking 1.2s]                │  │                       │
│  │ [tool] write_file follow_orb.rs│  │  shaders/follow_orb   │
│  │ [tool] cargo check (ok 4.2s)   │  │  ...                  │
│  │ [done] 3 files changed         │  │                       │
│  └────────────────────────────────┘  │                       │
├──────────────────────────────────────┴───────────────────────┤
│  > _  输入任务，Enter 发送，Alt+Enter 换行，/help 看命令     │  ← input
└──────────────────────────────────────────────────────────────┘
```

斜杠命令：`/persona` `/tools` `/memory` `/clear` `/policy` `/model` `/reload` `/quit`。

TUI 不是新 host，是 DevHost 的 EventHandler；通过 `tracing` 事件 + `notify` 文件事件订阅数据。

## 10. 跨平台支持

### 10.1 平台总表

| 关注点 | 决策 |
|--------|------|
| 本地 IPC | **默认 `127.0.0.1:0` TCP loopback**（四平台一致）。UDS / Named Pipe 作可选优化（feature gate `ipc-fast`）|
| 路径 | `PathBuf` + `dunce::canonicalize` 解析长路径/符号链接 |
| 大小写 | sandbox 比较走 `std::fs::metadata` 解析真实路径后比 `Path` 组件，**不依赖字符串** |
| 换行 | 工具输出统一 `"\n"`；写文件时尊重原文件 EOL |
| 进程调用 | `tokio::process::Command` 直调，**不经过 shell**（Windows `CREATE_NO_WINDOW` 由 `engine::platform::process` 封装）|
| TUI | ratatui + crossterm 跨平台；Windows 需 ConHost v2 / Windows Terminal；Android 需 Termux（见 §10.4）|
| 时间 | `std::time::Instant`（跨平台）|
| 通知 | `notify` 7 跨平台；Android 限制详见 §10.4 |
| 应用数据目录 | `engine::platform::app_data::dir()`：Win=`%APPDATA%/gearx`、macOS=`~/Library/Application Support/gearx`、Linux=`$XDG_DATA_HOME/gearx` 或 `~/.local/share/gearx`、Android=`Context::getFilesDir()`（由 `android-activity` 注入）|
| 编译 | `rust-toolchain.toml` stable；CI 四平台 `cargo test`（含 Android NDK toolchain）|

### 10.2 `engine::platform` 模块

集中所有平台相关代码（业务代码禁止出现 `#[cfg]`）：
- `ipc.rs`：`IpcChannel` trait + `TcpLoopbackChannel` 默认实现 + `IpcChannel::serve` 跨平台入口
- `path.rs`：`canonicalize_for_sandbox` / `is_within_sandbox` 工具
- `process.rs`：`tokio::Command` 封装，处理 Windows CREATE_NO_WINDOW 等
- `app_data.rs`：`app_data_dir()` 跨平台实现
- `tty.rs`：`is_tty()` / `tui_or_plain()` 决策
- `android/`：`#[cfg(target_os = "android")]` 子模块，集成 `android-activity` 0.6

### 10.3 Windows 特定

- TTY 探测用 `GetConsoleMode`（crossterm 内部）
- 长路径：`\\?\` 前缀（`dunce` 自动处理）
- 行尾：写文件保持原 CRLF/LF
- 进程：默认 `CREATE_NO_WINDOW` 避免弹黑窗

### 10.4 Android 特定

**4.1 工具链**：
```bash
rustup target add aarch64-linux-android armv7-linux-androideabi
cargo install cargo-apk
# Android SDK + NDK 由 Android Studio / cmdline-tools 装
```

**4.2 winit 集成**：
```toml
[target.'cfg(target_os = "android")'.dependencies]
winit = { version = "0.30", features = ["android-activity"] }
android_logger = "0.14"
```

`gearx-demo` 在 Android 上跑时，由 `android-activity` 启动 `NativeActivity`，其内嵌入 Rust 库；`winit::EventLoop` 接管事件循环。

**4.3 wgpu 后端**：
- 首选 **Vulkan**（`wgpu::Backends::VULKAN`），Android 5.0+ 普遍支持
- 备选 **GLES3**（通过 `wgpu::Backends::GL`）
- 自动 fallback（`request_adapter` 默认行为）

**4.4 TUI 在 Android**：
- `ratatui` + `crossterm` 编译过；但**默认无 TTY**
- 通过 `engine::platform::tty::is_tty()` 探测；非 TTY 时 `tui` 子命令自动降级为 `--plain` 输出（每行 JSON）
- 标准使用方式：**Termux 内启动 `gearx-agent tui`**
  - Termux 提供 PTY 与 `crossterm` 正常对接
  - Termux:API 可触发 Android Intent（如重新拉起 demo）
- 也支持第三方 terminal emulator：Alacritty/Termux:Float 等

**4.5 `cargo` / `fs` 写源码工具**：
- Android 设备无 cargo、无 rust 工具链
- `engine::agent::dev::tools::cargo` 在 `#[cfg(target_os = "android")]` 下编译为空（不注册）
- `fs::write_file` 同理：拒绝注册，policy 拒绝时返回明确错误
- 用户在 Android 跑 `gearx-agent tui` 时，`/tools` 列表会显示 `[unavailable on this platform]`

**4.6 `notify` 限制**：
- Android scoped storage 限制 `notify` 监听 `/sdcard` 等公共目录
- `gearx-agent` 启动时如果 `workspace_root` 不可监听，输出 warning 并降级为轮询

**4.7 网络 / 权限（AndroidManifest.xml）**：
```xml
<uses-permission android:name="android.permission.INTERNET"/>
<uses-permission android:name="android.permission.WAKE_LOCK"/>
<!-- Android 13+ 通知权限（仅当 demo 用本地通知时）-->
<uses-permission android:name="android.permission.POST_NOTIFICATIONS"/>
```

**4.8 gRPC 通信（PC ↔ Android）**：
- 开发者 PC：`adb reverse tcp:50051 tcp:50051`（一次性，PC→设备）
- 开发者 PC：`adb forward tcp:50052 tcp:50052`（一次性，设备→PC，如需）
- 设备 `gearx-demo` 监听 `0.0.0.0:50051`；PC `gearx-agent tui --connect 127.0.0.1:50051` 直连
- 同一 Wi-Fi 下可直接用设备 IP（无需 adb）

**4.9 LongTermStore 路径**：
- `FileLongTermStore` 用 `engine::platform::app_data::dir()` 解析
- Android 落地到 `/data/data/<pkg>/files/agent_memory.jsonl`，**应用卸载即清空**

**4.10 后台与电耗**：
- 后台运行时 tokio 任务仍存活；`WAKE_LOCK` 防止 CPU 休眠断 HTTP 长连接
- LLM 调用期间不主动让出；用户可在 TUI 配置 `decision_interval` 以节能

**4.11 Termux 化开发路径（v0.1 官方推荐）**：
- `gearx-agent tui` 在 Android 上**不自研终端**，**官方路径 = Termux**：
  1. 用户在 Play 商店装 [Termux](https://termux.dev/)
  2. `pkg update && pkg install -y git`
  3. `adb push target/aarch64-linux-android/release/gearx-agent /data/local/tmp/`
  4. `adb shell sh /data/local/tmp/termux-bootstrap.sh`（项目自带脚本）
- 引导脚本位于 `scripts/android/termux-bootstrap.sh`：
  - 拷 `gearx-agent` 到 Termux `$PREFIX/bin/`
  - 设置 `adb reverse tcp:50051 tcp:50051`
  - 启动 demo 时显示一行提示：`运行 gearx-agent tui --connect 127.0.0.1:50051`
- **优势**：复用 Termux 完整 PTY/VTE/键盘/剪贴板；`gearx-agent` 不感知宿主
- **v0.2 候选**：可选 "GearX-Term" 伴侣 APK（仅启动 + 渲染 `gearx-agent tui`），单 App 体验

### 10.5 iOS 未来兼容（仅记录，不实现）

`engine::platform` 抽象为 iOS 留口子：仅需新增 `platform/ios/` 子模块提供 `app_data_dir()` 的实现。TUI 在 iOS 同样需要外部 terminal 应用。v0.1 不实现，但保持 trait 边界清晰。

## 11. 测试策略

| 层级 | 内容 | 工具 |
|------|------|------|
| 单元 | `Tool` 实现 | `#[test]` |
| 单元 | `Prompt::render` 快照 | `insta` |
| 单元 | `AgentState` 状态机迁移 | `proptest` |
| 集成 | runtime 决策闭环 | `MockBackend` |
| 集成 | dev 沙箱不逃逸 | 临时目录越界测试 |
| 端到端 | 整条回路 | 启 demo + 注入 Agent + MockBackend 喂脚本 → 断言 ECS |
| 跨平台 | 沙箱 / IPC / 路径 / 应用数据目录 | CI 四平台矩阵（Win / Mac / Linux / Android NDK）|

### 11.1 MockBackend

```rust
pub struct MockBackend {
    pub script: Mutex<VecDeque<LlmResponse>>,
    pub recorded: Mutex<Vec<LlmRequest>>,
}
impl LlmBackend for MockBackend { /* pop or script-based */ }
```

## 12. 演化路径

- **v0.1（本 spec）**：runtime Agent + dev TUI + TCP loopback gRPC + Android 运行时（基础）+ 模块热拔插（native）+ 9-plan 实现拆分
- **v0.2**：WASM Module loader（wasmtime 集成）+ 本地推理后端（llama.cpp / candle）作 feature gate
- **v0.3**：Web dashboard + 多 IDE 客户端（复用 gRPC 协议）
- **v0.4**：in-engine editor（与 editor 团队协同）
- **v0.5**：iOS 目标（补全 §10.5 占位）
- **v0.6**：Android 上的 TUI 优化（自带 terminal renderer、避免依赖 Termux）

## 13. 风险与缓解

| 风险 | 缓解 |
|------|------|
| LLM 推理时延扰动主循环 | 异步 ticket + Cooldown + 事件驱动（已有）|
| Agent 工具越权 | `PermissionPolicy` + sandbox + max_tool_calls |
| 远程 API 不可用 | Disabled 软态 + 重试预算 + tracing 可观测 |
| 跨平台路径差异 | `engine::platform::path` 集中处理；测试覆盖 |
| gRPC 在 Windows 命名管道兼容性 | 默认走 TCP loopback，绕开平台差异；UDS/Named Pipe 作可选 |
| LLM 成本失控 | `max_tool_calls` 硬上限 + quota 计数 + Cooldown 降速 |
| NPC 跨会话记忆膨胀 | `FileLongTermStore` 自动按 tag 淘汰（待 v0.2 实现 compaction）|
| **Android wgpu 后端差异** | 优先 Vulkan，GLES3 fallback；CI 跑 `cargo apk build` 验证 |
| **Android 无终端导致 TUI 失败** | `engine::platform::tty::is_tty()` 探测，非 TTY 自动降级 `--plain` 输出 |
| **Android 设备无 `cargo` 工具链** | dev 工具 `#[cfg(not(target_os = "android"))]`；运行时工具无依赖，正常工作 |
| **Android scoped storage 限制 `notify`** | 启动时探测监听能力，失败则降级轮询 |
| **Android 后台 CPU 休眠断 LLM 长连接** | `WAKE_LOCK` 权限；`interval` 可调 |
| **Android APK 体积膨胀** | release profile 已有 `lto + strip`；dev tools 不打进 APK（`agent-dev` 默认关闭）|
| **dev↔Android 通信需 adb reverse** | 文档化流程；同 Wi-Fi 下提供 IP 直连备选 |

## 14. 待办（v0.1 不做）

- 本地推理后端
- Web dashboard
- in-engine editor
- 长期记忆 compaction
- 多人/多 Agent 协作（multi-agent）
- Agent 自学习（fine-tune pipeline）

---

## 15. 模块系统（WASM 动态加载）

### 15.1 设计动机（Linux 化）

把"每个子模块可热拔插"作为硬约束。Agent 暴露给世界的所有能力（Tool / Backend / Memory / Perception 适配 / Persona）均以 **Module** 形式存在，运行时可装载、卸载、热重载。**类比 Linux kernel**：
- 极小稳定 `kernel`（ABI 固定，不轻易变）
- 大量 built-in 静态链接模块（默认装载）
- `.ko` 等价物 = WASM Module（运行期可装载）

**两种 Module**：
- **Native Module**：Rust 实现的 `Module` trait；性能无损耗；可静态链接也可作为 `cdylib` 动态链接（v0.2+）
- **WASM Module**：编译为 `.wasm` 文件，由 `wasmtime` 加载；沙箱 + 跨语言 + 真热拔插

**关键决策**：
- `Tool` / `LlmBackend` / `LongTermStore` / `PerceptionSource` 这些**核心 trait 放在 `kernel/agent_core/`**——纯 trait，无实现，零外部依赖
- WASM 是**适配层**：Module 在 install 时通过 HostEnv 注册的是 native Tool 包装（WasmTool 适配器）
- 这样 kernel 不被 WASM 概念污染，单元测试不需要 wasmtime
- 任何 module **不能**反向依赖 kernel 内部细节

### 15.2 Module trait（Native）

```rust
pub trait Module: Send + Sync {
    fn name(&self) -> &str;
    fn version(&self) -> &SemVer;
    /// 描述本模块会注册哪些工具（用于 /tools 命令、权限预检）
    fn manifest(&self) -> ModuleManifest;
    /// 注册到 HostEnv
    fn install(&self, env: &mut HostEnv) -> Result<(), ModuleError>;
    /// 反注册；idempotent
    fn uninstall(&self, env: &mut HostEnv) -> Result<(), ModuleError>;
}
```

### 15.3 HostEnv（Module 看到的世界）

```rust
pub struct HostEnv {
    pub world: UnsafeWorldCell,           // 校验后传入
    pub tools: &mut ToolRegistry,
    pub backends: &mut BackendRegistry,
    pub memory: &MemoryStore,
    pub prompt: &mut PromptRegistry,
    pub log: &tracing::Span,              // 结构化日志
    pub policy: &PermissionPolicy,        // 权限边界
}
```

Module **不能**直接拿这些引用出 HostEnv；`install/uninstall` 是受控上下文。

### 15.4 ModuleRegistry

```rust
pub struct ModuleRegistry {
    modules: HashMap<ModuleId, LoadedModule>,
}

pub enum LoadedModule {
    Native(Arc<dyn Module>),
    Wasm(Arc<WasmModuleInstance>),
}

impl ModuleRegistry {
    pub fn install(&mut self, m: LoadedModule) -> Result<(), ModuleError>;
    pub fn uninstall(&mut self, id: ModuleId) -> Result<(), ModuleError>;
    pub fn reload(&mut self, id: ModuleId) -> Result<(), ModuleError>;  // 卸载后重装
    pub fn discover(dir: &Path) -> Result<Vec<ModuleDescriptor>, ModuleError>;
}
```

### 15.5 WASM Module（v0.1 留位，**实现排到 Plan 9**）

- **运行时**：`wasmtime` 24
- **ABI**（v0.1 选 `wasmtime::component` / WIT）：
  ```wit
  // module.wit
  interface module {
      name: func() -> string;
      version: func() -> string;
      install: func(env: host-env) -> result;
      uninstall: func(env: host-env) -> result;
  }
  interface host {
      register-tool: func(spec: tool-spec) -> u32;
      unregister-tool: func(id: u32) -> result;
      log: func(level: u8, msg: string) -> result;
      world-spawn: func(spec: entity-spec) -> result<u32, host-error>;
  }
  ```
- **Manifest**（`module.toml`）：
  ```toml
  [module]
  name = "follow_orb"
  version = "0.1.0"
  entry = "module.wasm"
  permissions = ["WorldRead", "WorldWrite"]
  
  [[tools]]
  name = "spawn_follow_orb"
  description = "Spawn an entity that follows the player"
  schema = { type = "object", ... }
  ```
- **沙箱**：WASM 线性内存 + 显式 import；不能直接访问 host
- **热重载**：`notify` 监听 `.wasm` 文件 → `ModuleRegistry::reload(id)`

### 15.6 性能预算

- WASM 工具调用 FFI 开销 ~100ns–1μs
- **热路径（每帧 dispatch）**优先 native tool
- WASM 适合 dev-time / 启动期 / 配置期调用

### 15.7 限制

- WASM 里 async 复杂 → WASM tool **保持同步**；host 提供 `HostEnv::spawn` 帮助跨边界
- 资源所有权：每个 WASM 实例独占线性内存；reload 时实例销毁重建
- 状态保存：Module 需实现 `save_state` / `restore_state` 钩子，host 持久化

### 15.8 与现有系统的关系

| 现有概念 | WASM 化后 |
|----------|-----------|
| `Tool` trait | 不变；WasmTool 是包装它的适配器 |
| `ToolRegistry` | 不变；WASM tool 走与 native 同一注册路径 |
| `Permission` | 不变；Manifest 声明 + HostEnv 校验 |
| 编译期 feature | 不变；WASM 是**运行期**的额外一层 |
| `register_fn` | 不变；动态注册依然支持（REPL/脚本）|

### 15.9 演化路径调整

- **Plan 0（新增任务）**：定义 `Module` trait + `HostEnv` + `ModuleRegistry` + `ModuleManifest`（仅 native，无 WASM）
- **Plan 1-8**：每个 plan 的产出以**一个 Module** 的形式存在，注册到 `ModuleRegistry`
- **Plan 9（新增）**：WASM Module loader（wasmtime 集成 + WIT 定义 + Manifest 解析 + 热重载）
