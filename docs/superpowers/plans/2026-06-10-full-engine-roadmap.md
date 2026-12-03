# GearX 完整引擎路线图 (2026-06-10 → 完整可用引擎)

> **状态（2026-12-03）：** M1、M2 已交付；M3 起由 [docs/ROADMAP.md](../../ROADMAP.md) 接替。本文保留为历史路线图。

> **For agentic workers:** 这是 high-level 总路线图，不是单 plan 的 bite-sized tasks。每一节对应一个独立的 plan 文档，由后续 sub-plan-driven 流程逐个执行。每个 milestone 自身也是可独立 ship 的子项目。

**Goal:** 把"目前能跑 demo + Agent 决策 + WASM 模块生态"的引擎骨架，补到一个开发者能真正拿它做中等规模游戏（demo 级小作品，如塔防 / 平台跳跃 / 简易 FPS），并部署到 Windows / Linux / Android 三平台的完整可用引擎。

> **范围说明:** macOS 和 iOS 不在 v1.0 范围内（项目无相关需求 + Mac CI 资源消耗过高）。`engine::platform` 抽象仍按 spec 留出 iOS 扩展口子，但**不验证、不打包、不出文档**。

**当前状态（2026-06-10）:**
- 154 tests pass（11 kernel-types + 6 sdk + 146 gearx lib + 2 demo + 1 wasm_e2e + 1 ignored sdk_e2e）
- 154 测试覆盖：kernel + module 系统 + Agent runtime + OpenAI/Anthropic backend + EngineHost TCP/gRPC + TUI + WASM 加载器 + WASM SDK 工具链
- 154 测试缺口：渲染层、ECS 业务组件、资产管线、输入系统、物理、音频、动画 — **均无测试**

**架构基线（已建立、不再重做）:**
- `engine::kernel` 稳定核心（Module / HostEnv / Registry / IPC / Agent core traits）
- `engine::modules::*` feature-gated 子系统
- 5-crate workspace: `gearx` + `gearx-kernel-types` + `gearx-sdk` + `gearx-sdk-macros` + `gearx-sdk-cli`
- Linux 化分层（kernel / built-in / optional / 第三方）

---

## 路线图总览

```
M1 引擎骨架补齐     M2 物理/音频/动画     M3 编辑器/工具链     M4 跨平台/打包
  │                    │                    │                    │
  ▼                    ▼                    ▼                    ▼
M5 多人/网络       M6 性能/工具         M7 文档/生态         M8 Component-model
  │                    │                    │                    │
  └────────────────────┴────────────────────┴────────────────────┘
                                   │
                                   ▼
                          完整可用引擎 v1.0
```

| Milestone | 计划数 | 测试增量 | 预计代码增量 | 关键交付 |
|-----------|--------|----------|--------------|----------|
| M1 骨架补齐 | 5 plans | +30 | ~4000 行 | Input / glTF / Scene 序列化 / 真实游戏 demo |
| M2 物理音频动画 | 4 plans | +25 | ~3500 行 | rapier 集成 / kira 集成 / 关键帧动画 |
| M3 编辑器工具链 | 3 plans | +20 | ~3000 行 | Scene 编辑器 / 资产浏览器 / 调试控制台 |
| M4 跨平台打包 | 2 plans | +15 | ~1500 行 | Android 验证 / Win+Linux 打包 |
| M5 多人网络 | 3 plans | +20 | ~2500 行 | 可靠/不可靠通道 / 复制层 / server-auth demo |
| M6 性能工具 | 3 plans | +10 | ~1500 行 | wgpu-profiler 集成 / 内存池 / 回归基准 |
| M7 文档生态 | 3 plans | +5 (含 doc-test) | ~5000 字 + 8 示例 | 用户文档 / SDK 示例 / CI |
| M8 CM 升级 | 4 plans | +15 | ~2500 行 | WIT 化 ABI / 内存池 / pubgrub / uninstall |
| **合计** | **27 plans** | **+140** | **~20k 行** | |

---

## M1: 引擎骨架补齐（Input / Asset / Scene / Real Game Demo）

**背景:** 当前 demo 是一个旋转三角形 + 一个 EchoTool。距离"开发者能开始做游戏"还差：键盘鼠标是 winit 裸事件，模型只有 3 顶点硬编码，场景无法序列化保存，没有"真实游戏"作为可参考的样例。

### M1.1: Input 系统

**目标:** 抽出 winit 事件，建立引擎级 `InputState` 资源（Keyboard / Mouse / Gamepad），让业务系统 `Query<Res<InputState>>` 直接读。

**范围:**
- 新增 `engine::input::InputState`（`Res<InputState>` 资源 + `ResMut<InputState>` 写）
- 新增 `engine::input::InputEvent` 流（按下/释放/移动）
- `GearXEngine::run` 事件循环里桥接 `winit::WindowEvent` → `InputState`
- 支持 Keyboard（`KeyCode` 数组）+ Mouse（位置 / delta / 按钮）+ Gamepad（gilrs 0.11）
- 加 `egui` 风格 immediate-mode 抽象（`pressed(Button) / just_pressed(Button) / axis(Axis)`）

**不进 M1.1:**
- 触摸输入（Android）→ M4
- 输入重绑定 / 配置文件 → 后续
- 输入录制回放 → 后续

**验证:** 9 个单元 + 1 个集成（demo 玩家用 WASD 移动 cube）

### M1.2: glTF 资产加载器

**目标:** 加载 `.gltf` / `.glb`，抽出 Mesh / Material / Texture，统一进 `ResourceManager` 缓存。

**范围:**
- 新增 `engine::assets::gltf::load_gltf(path, device, queue) -> Scene`
- Mesh → `Vec<MeshComponent>`，每个 primitive 独立 entity
- Material → PBR 基础（metallic-roughness）uniform buffer
- Texture → 复用现有 `Texture` 类型
- 动画 → 仅采样器数据（实际播放留 M2.3）

**不进 M1.2:**
- Draco / meshopt 压缩 → 后续
- 骨骼蒙皮 → M2.3
- 资产 pipeline 烘焙 → 后续

**验证:** 加载 KhronosGroup `Box.glb` / `Duck.glb` / `Sponza.glb`，断言顶点数 / 材质数 / 纹理引用

### M1.3: Scene 序列化（RON 格式）

**目标:** 用 RON（Rusty Object Notation）保存/加载整个 ECS world。

**范围:**
- 新增 `engine::scene::Scene::save(&World, path) / load(&mut World, path)`
- 用 `bevy_ecs::reflect` 注册组件（TransformComponent / MeshComponent / ...）
- RON 格式：`Scene(name: "main", entities: [Entity(transform: ..., mesh: ...)])`
- 版本号字段（前向兼容预留）

**不进 M1.3:**
- 增量保存 / undo / redo → 后续
- 二进制格式（bincode / postcard）→ 后续
- 关系引用 entity（Parent / Children）→ M3 编辑器前再做

**验证:** 保存 → 加载 → assert 实体数 / 组件值不变

### M1.4: 真实游戏 Demo（"小行星射击"）

**目标:** 用 M1.1-M1.3 的能力拼一个完整可玩 demo：玩家飞船 WASD 移动 + 鼠标瞄准 + 射击小行星，碰撞后销毁。

**范围:**
- `examples/asteroids/` 工作空间 member
- glTF 加载飞船 / 子弹 / 小行星模型
- 物理用 M2.1（rapier 集成前先用简单 AABB 占位）
- 分数 / 死亡 / 重开 UI
- 800 行左右

**不进 M1.4:**
- 联网对战 → M5
- 高级特效（粒子 / 屏幕震动）→ 后续
- 关卡编辑器 → M3

**验证:** demo 能启动、能看到模型、按键能响应（不需要 unit test，由人工 smoke）

### M1.5: ECS 通用业务组件

**目标:** 把 demo 里反复用到的模式抽到 engine 层。

**范围:**
- `Velocity` / `Acceleration` 组件 + 基础运动 system
- `Lifetime` 组件 + 自动销毁 system
- `Aabb` 组件 + 重叠检测（无物理前用）
- `Name` 组件（entity 名字，debug 友好）

**验证:** 单元测试 + asteroids demo 用上

---

## M2: 物理 / 音频 / 动画

**背景:** `rapier2d` 和 `kira` 已经在 Cargo.toml 留 feature gate 但未实现。动画完全是空。

### M2.1: rapier2d 集成（2D 物理）

**目标:** 打开 `physics` feature 后，提供 `RigidBody` / `Collider` 组件和 `PhysicsSet`。

**范围:**
- 替换 M1.4 的 AABB 占位为真物理
- 同步 ECS RigidBody ↔ rapier RigidBody 双向
- 碰撞事件 → ECS `CollisionEvent` 资源
- 2D only（3D 留 M2.1b）

### M2.1b: rapier3d 集成（3D 物理）

**目标:** 同样模式搬到 3D，给 M1.2 的 glTF demo 用。

### M2.2: kira 音频集成

**目标:** 打开 `audio` feature 后，提供 `AudioManager` 资源，支持 `play(Handle<Sound>) / play_3d(pos, ...)`。

**范围:**
- `Sound` 资源（OGG / WAV，从 `assets/audio/`）
- 2D / 3D spatial audio
- 音量 / 静音 / 暂停
- 资源热重载

### M2.3: 关键帧动画 + 骨骼蒙皮

**目标:** glTF 的 animation 通道能播。

**范围:**
- `AnimationClip` 资源（采样器 / 通道 / 时间线）
- `AnimationPlayer` 组件（state: Playing / Paused / time）
- 简单骨骼蒙皮（GPU 蒙皮 via skinning uniform）
- 状态机风格 blend（线性 / cross-fade）

**不进 M2.3:**
- IK / FABRIK → 后续
- Animation Blueprint（UE 风格）→ 后续

### M2.4: 性能特效（粒子 / 屏幕震动）

**目标:** 给 asteroids demo 加爆炸粒子和受击震动。

**范围:**
- `ParticleSystem` 组件 + compute shader 模拟
- `CameraShake` 组件
- 简单后处理（bloom 占位）

---

## M3: 编辑器 / 工具链

**背景:** spec 明确说"v0.1 不做完整 editor"。M3 把范围限定在 dev-side 工具，不做 in-engine GUI。

### M3.1: Scene 编辑器（独立 TUI / 终端应用）

**目标:** TUI 形式（ratatui）能列 entity、改 component 值、保存场景。

**范围:**
- 新 binary `gearx-scene-editor`（feature-gated）
- ratatui 三栏：entity list / component list / property editor
- 通过 EngineHost gRPC（Plan 6）连到 demo
- 写场景 → gRPC `ApplyPatch` → demo 重加载

### M3.2: 资产浏览器

**目标:** TUI 形式浏览 `assets/` 目录、预览 glTF 缩略图（gltf-io 静态截图）。

**范围:**
- 新 binary `gearx-asset-browser` 或合并入 M3.1
- 文件树 + 过滤 + metadata
- glTF 头部解析（不渲染）

### M3.3: 调试控制台

**目标:** 嵌入 demo 窗口（按 F12 弹出），可执行 `set_position` / `spawn_entity` 等命令。

**范围:**
- `engine::debug_console::ConsoleState` 资源
- 命令注册 `trait ConsoleCommand`
- `gearx::command::set_position` / `spawn` / `reload_module` / `dump_fps` 等内置命令
- WASM 模块也能注册命令（通过 HostEnv）

---

## M4: 跨平台 / 打包

**背景:** spec 里有完整的 Android 章节，但没真跑过；iOS 章节按本次决策**删除**。

### M4.1: Android 端到端验证

**目标:** 在真机/模拟器上跑通 gearx-demo + gearx-agent tui，Termux 化 dev workflow。

**范围:**
- `cargo apk build` 跑通
- 验证 Vulkan 后端，GLES3 fallback
- Termux bootstrap 脚本（spec §10.4）落地
- `adb reverse` 流程文档化

**不进 M4.1:**
- 自带 terminal（v0.6 占位）
- iOS / macOS — **不在 v1.0 范围**

### M4.2: 桌面打包脚本（Windows + Linux）

**目标:** 提供 Windows MSI / Linux AppImage 构建脚本。

**范围:**
- GitHub Actions workflow 跑两平台 release
- 模板 `packaging/<platform>/` 目录
- 桌面快捷方式 / 卸载
- **不打包 macOS DMG**（不在 v1.0 范围）

---

## M5: 多人 / 网络

**背景:** gRPC 是 dev↔engine 通道，不是游戏网络层。M5 加游戏层。

### M5.1: 网络原语（reliable / unreliable）

**目标:** `NetworkChannel` 抽象，支持 UDP（默认）+ WebTransport（未来）。

**范围:**
- `engine::net::Channel` trait + `UdpChannel` 实现
- Reliable（sequence + ack）/ Unreliable（fire-and-forget）
- 端到端加密（noise protocol）占位
- 跨平台（Win/Linux；Android 跟桌面同套）

### M5.2: 复制层

**目标:** 标记 `#[replicated]` 的组件自动同步到客户端。

**范围:**
- `engine::net::replicated` 属性宏 / derive
- 增量更新（脏标记）
- 客户端预测 + 服务器对账（基础版本）

### M5.3: 多人 Asteroids Demo

**目标:** 把 M1.4 的 asteroids 改成 2-4 人对战。

**范围:**
- 1 个 server binary + N 个 client binary
- lobby / 匹配 / 战斗 / 结算
- ~600 行

---

## M6: 性能 / 工具

### M6.1: wgpu-profiler 集成

**目标:** 打开 `profiler` feature 后，能 dump GPU 时间到 Chrome trace。

**范围:**
- `RenderBackend` 接受 `wgpu_profiler::GpuProfiler` 可选项
- 帧时间 dump 到 `traces/<timestamp>.json`
- TUI 集成（M3.1 加 1 个 panel）

### M6.2: WASM 内存池（Plan 7.5.1 落地）

**目标:** `WasmInstance::invoke_tool` 不再每次 grow 内存。

**范围:**
- 维护 `WasmInstance` 的 high-water-mark
- 复用已 grow 页面，仅在 args > HWM 时再 grow
- 单元测试

### M6.3: 性能回归基准

**目标:** `cargo bench` 能跑一组关键路径（ECS 1k entity update / WASM invoke 1k 次 / glTF 加载 10 个）。

**范围:**
- `criterion` 基准
- GitHub Actions 跑 + 报告

---

## M7: 文档 / 生态

### M7.1: 用户文档（mdbook）

**目标:** `docs/book/` 一份完整手册。

**范围:**
- Tutorial（"5 分钟写一个小行星"）
- How-to（"加一个新 Tool" / "加一个新 LlmBackend" / "写一个 WASM Module"）
- Reference（API 完整注释 → mdbook 自动渲染）
- Explanation（架构图 / 设计 rationale）

### M7.2: SDK 示例扩充

**目标:** `examples/` 下至少 8 个真实可跑示例。

**范围:**
- `greeter_wasm`（已有）
- `http_tool_wasm`（用 `host::http::get`）
- `kv_wasm`（用 `host::kv`）
- `tts_wasm`（用 OpenAI TTS API）
- `physics_2d_demo`（rapier）
- `audio_demo`（kira）
- `net_demo`（M5.1）
- `asteroids`（M1.4）

### M7.3: CI/CD 流水线

**目标:** PR 触发测试，main 触发 release。

**范围:**
- GitHub Actions: build + test 矩阵（Win / Mac / Linux）+ cargo clippy + cargo fmt
- Release workflow: 4 平台二进制 + 文档站部署
- 缓存 target/ 加速

---

## M8: Component-model 升级（Plan 7.5.1-7.6 落地）

### M8.1: WASM 内存池（与 M6.2 合并实现）

### M8.2: WIT 化 ABI（Plan 7.5.2）

**目标:** 用 `cabi_realloc` + multi-value 替代 `(ptr << 32) | len` 手卷打包。

**范围:**
- `wit/gearx-module.wit` 加 `tool-invoke: func(args: list<u8>) -> result<list<u8>, tool-error>`
- 引擎端用 `wasmtime::component` 而非 core wasm
- 保留 v0.1 兼容模式 1 个 minor 版本

### M8.3: pubgrub 全量求解（Plan 7.3）

**目标:** `ModuleRegistry::install` 不再只校验存在，而是 `DependencyProvider` 求解 + 冲突检测。

**范围:**
- `pubgrub` crate 集成
- 报错信息人类可读
- 单元测试 + e2e

### M8.4: uninstall 引用检查（Plan 7.4）

**目标:** `ModuleRegistry::uninstall` 拒绝"还有别人依赖"的目标，反向依赖图持久化。

**范围:**
- `depends_on` 持久化到 registry
- 反向依赖图
- 错误信息："3 modules depend on acme/greet: a, b, c"

---

## 阶段验收里程碑

| 阶段 | 验收标准 |
|------|----------|
| **Alpha** (M1 完) | 能跑 asteroids demo，能加载 glTF，能存读场景，输入响应正常，154 + 30 = ~184 tests pass |
| **Beta** (M2-M3 完) | 物理 / 音频 / 动画全开，editor 雏形可用，~229 tests pass |
| **RC** (M4-M5 完) | Win/Linux/Android 都能 build，多人 demo 可玩，~264 tests pass |
| **v1.0** (M6-M8 完) | 性能基线建立，文档完整，CI 绿，3 平台 (Win/Linux/Android) 全部能 build，~284 tests pass |

---

## 执行顺序建议

按依赖关系最小化并行风险：

```
Wave 1: M1.1, M1.2, M1.3, M8.1   (并行走 — 互不依赖)
        ↓
Wave 2: M1.4 (依赖 M1.1+M1.2+M1.3), M1.5, M2.1, M2.2
        ↓
Wave 3: M2.3, M2.4, M3.1, M3.2, M3.3, M8.2
        ↓
Wave 4: M4.1, M4.2, M4.3, M5.1, M6.1
        ↓
Wave 5: M5.2, M5.3, M6.2 (=M8.1), M6.3, M7.1, M7.2, M7.3, M8.3, M8.4
        ↓
v1.0
```

每个 milestone / plan 写**独立 plan 文档**（参照 `2026-06-09-wasm-sdk-plan.md` 的格式），不在这份总路线图里展开 bite-sized tasks。

---

## 关键决策（待确认）

| 决策点 | 选项 | 建议 |
|--------|------|------|
| 编辑器形态 | TUI / egui GUI / Web (wasm) | **TUI**（v0.1 兼容 spec，资源占用最低） |
| 网络传输 | UDP / WebTransport / ENet | **UDP**（v0.1） + WebTransport（v0.2 跟进） |
| 复制层模式 | Server-authoritative / Lockstep / P2P | **Server-authoritative**（最易落地） |
| 资产格式 | glTF only / 自研 binary | **glTF only**（生态成熟） |
| 物理 | rapier（已有 dep）/ PhysX / 自研 | **rapier**（2D + 3D，feature gate 已在） |
| 音频 | kira（已有 dep）/ rodio | **kira**（feature gate 已在，3D 更好） |
| CI 平台 | Win/Mac/Linux/全平台 | **Win + Linux**（macOS 不在 v1.0 范围） |

---

## 关联 spec / plan 索引

- [agent-first-class-design.md](2026-06-08-agent-first-class-design.md) — 总愿景 / Linux 化分层 / Android 详细
- [wasm-module-loader-design.md](2026-06-08-wasm-module-loader-design.md) — WASM loader 设计
- [wasm-sdk-design.md](2026-06-08-wasm-sdk-design.md) — SDK 设计
- [grpc-adapter-design.md](2026-06-08-grpc-adapter-design.md) — gRPC 设计
- [2026-06-08-plan-0..6 + 2026-06-09-wasm-sdk-plan.md] — 已完成 plan

## Anti-patterns（沿用 AGENTS.md）

新增 / 改动代码前必读：
- `engine::kernel` 仍 `#![deny(unsafe_code)]`
- Module 不能反向依赖 kernel 内部
- 不引入新的 type erasure
- bevy_ecs `#[derive(Component)]` 在 enum 上可用
- 编辑器 / 工具可 `#[cfg(not(target_os = "android"))]`，runtime 业务不
