# In-Engine Editor + Agent Panel Design

**Status:** Draft v0.1
**Date:** 2026-06-10
**Author:** Brainstorming session (user + assistant)

## 1. 背景与目标

当前 `gearx-demo` 是裸游戏 binary, 跑起来就是游戏窗口。开发者:
- 不能可视化地编辑场景
- 不能方便地加 / 改 / 删 entity
- 不能跟游戏内 Agent 对话
- 不能让 Agent 协作开发游戏

### 1.1 目标

把 `gearx-demo` 改造成"**editor 优先**"的单一 binary。默认开 editor,带:
- 5 个面板 (Agent 左 / Viewport 中 / Hierarchy-Inspector-Assets 右侧 tab / Console-Status-Log 下方 tab)
- Agent 面板是**主面板**, 占据整个左侧, 让开发者与 Agent 多轮对话, Agent 通过 12 个 editor 工具直接修改场景 / 实体
- 11 个 plan 串行实现 (本期不含 script editor)

### 1.2 非目标 (本期 v1.0)

- 3D viewport / 3D gizmo
- Script editor (Rust / Lua / 自研 DSL) — **明确不做**
- `--build` 出独立 .exe (v0.3+)
- 资源 .pak 打包 (v0.2+)
- Live-reload 业务代码 (v0.3+)
- TUI 退役 — **保留** `gearx-tui` 给 headless / SSH 用, 但日常开发走 editor 内嵌面板
- Plugin 系统 (v0.3+)

## 2. 设计原则

1. **Editor IS the engine** — 没有 "editor binary" 和 "game binary" 的区分, 单一 binary 通过 mode flag 切换
2. **In-process EngineHost** — editor 内嵌 `HostState` (拆出 `EngineHostCore` 去掉 TCP 依赖), Agent 面板走 in-process channel; TUI 仍可用 (走 TCP)
3. **Agent-first 布局** — Agent 面板占整个左侧 (主面板), Viewport 退到中央, Hierarchy/Inspector/Assets 右侧 tab, Console/Status/Log 下方 tab
4. **复用现有 `Tool` trait** — 12 个 editor 工具全部 `impl Tool`, 注册到 `ToolRegistry` resource, EngineHost 路由过去
5. **bevy_reflect 自动 inspector** — 11 个组件全加 `#[derive(Reflect)]`, `ReflectInspector` widget 走反射
6. **Editor world ≠ Play world** — play 时克隆, stop 时丢弃 (除非选择保留改动)
7. **TDD 节奏** — 11 个 plan 每个 4-10 测试, 累计 +68 测试
8. **Feature-gate 一切** — `editor` feature 默认开, 用户可用 `default-features = false` 砍掉 (TUI 还是能跑)

## 3. 整体架构

```
                    ┌──────────────────────────────────────────────┐
                    │       gearx (单一 binary, editor 优先)         │
                    │                                               │
                    │  ┌────────────────────────────────────────┐   │
                    │  │  Editor Mode (默认)                     │   │
                    │  │  ┌──────┬─────────────┬────────────┐   │   │
                    │  │  │      │             │ H | I | A  │   │   │
                    │  │  │Agent │  Viewport   ├────────────┤   │   │
                    │  │  │ (主) │   (中)      │ <tab 1/3>  │   │   │
                    │  │  │      │             │            │   │   │
                    │  │  │      ├─────────────┤            │   │   │
                    │  │  │      │ C | S | L    │            │   │   │
                    │  │  └──────┴─────────────┴────────────┘   │   │
                    │  │  Toolbar (top) / Status (bottom)        │   │
                    │  └────────────────────────────────────────┘   │
                    │  ┌────────────────────────────────────────┐   │
                    │  │  Play Mode (--play foo.ron)             │   │
                    │  │  • 隐藏 egui chrome (全屏 Viewport)      │   │
                    │  │  • Play world 跑 ECS schedule            │   │
                    │  │  • Esc / F1 回到 editor                  │   │
                    │  └────────────────────────────────────────┘   │
                    │  ┌────────────────────────────────────────┐   │
                    │  │  EngineHostCore (in-process)            │   │
                    │  │  • HostState (Backend + ToolRegistry)   │   │
                    │  │  • EngineHostServer (TCP wrapper, 给TUI) │   │
                    │  │  • Agent panel 直接用 EngineHostCore     │   │
                    │  └────────────────────────────────────────┘   │
                    │  ┌────────────────────────────────────────┐   │
                    │  │  Editor Shared                          │   │
                    │  │  • Asset filesystem (notify hot-reload) │   │
                    │  │  • CommandStack (undo/redo)             │   │
                    │  │  • Selection state                       │   │
                    │  │  • Scene save/load (RON, M1.3 复用)      │   │
                    │  │  • egui_dock layout 持久化              │   │
                    │  └────────────────────────────────────────┘   │
                    └──────────────────────────────────────────────┘
```

## 4. 5-区域布局 + Tab 容器

```
┌─────────────────────────────────────────────────────────────────────┐
│ Toolbar (top, full-width):                                          │
│  [▶ Play][⏸ Pause][⏹ Stop] [Select|Move|Paint]                     │
│  [Scene: foo.ron ▼]  [Provider: openai ▼] [Model: gpt-4o ▼]         │
├─────────────┬─────────────────────────────────┬──────────────────────┤
│             │                                 │  ┌────────────────┐ │
│             │                                 │  │Hier|Insp|Asset│ │
│  AGENT      │                                 │  ├────────────────┤ │
│  PANEL      │           VIEWPORT              │  │                │ │
│  (左,主)    │           (中)                  │  │ <right tab>    │ │
│             │                                 │  │                │ │
│  transcript │                                 │  │                │ │
│  (scroll)   │                                 │  │                │ │
│             │                                 │  │                │ │
│  [input ▸]  ├─────────────────────────────────┤  │                │ │
│             │  ┌─────────────────────────────┐│  │                │ │
│             │  │Conso|Status|Log             ││  │                │ │
│             │  ├─────────────────────────────┤│  │                │ │
│             │  │ <bottom tab>                ││  │                │ │
│             │  └─────────────────────────────┘│  └────────────────┘ │
├─────────────┴─────────────────────────────────┴──────────────────────┤
│ Status bar: fps=60.0  entities=12  selected=#E2  tool=Select         │
└─────────────────────────────────────────────────────────────────────┘
```

**Region 边界 (用户定义)**:
- **左侧固定**: Agent panel (transcript + input), 宽 ~400px, 不 tab 切换
- **中央固定**: Viewport (主画面), 自适应尺寸
- **右侧**: `egui_dock::DockArea` 含 3 个 tab (Hierarchy | Inspector | Asset Browser), 默认 Hierarchy
- **Viewport 下方**: `egui_dock::DockArea` 含 3 个 tab (Console | Status | Log), 默认 Console
- **顶部**: Toolbar (full-width, 单行)
- **底部**: Status bar (full-width, 单行)

**Active tab 持久化**:
- `ActiveRightTab` resource (enum: Hierarchy / Inspector / Assets)
- `ActiveBottomTab` resource (enum: Console / Status / Log)
- 保存到 `~/.gearx/editor_layout.json`

## 5. 模块结构

### 5.1 新建文件

```
crates/gearx/src/engine/editor/
├── mod.rs                       # EditorApp 顶级状态机
├── app.rs                       # EditorApp (Boot / Editor / Playing / Paused)
├── chrome/
│   ├── mod.rs                   # 5 个 chrome 组件统一调度
│   ├── toolbar.rs               # 顶部工具条
│   ├── status_bar.rs            # 底部状态条
│   ├── hierarchy.rs             # Entity tree
│   ├── inspector.rs             # bevy_reflect 自动 + 自定义
│   ├── asset_browser.rs         # filesystem 树
│   ├── console.rs               # log + command line
│   └── viewport.rs              # wgpu render target
├── docking.rs                   # egui_dock state + 布局持久化
├── selection.rs                 # SelectedEntity resource
├── commands.rs                  # Command trait + CommandStack
├── agent/
│   ├── mod.rs                   # Agent panel + EngineHost 集成
│   ├── panel.rs                 # transcript UI + input box
│   ├── tools/
│   │   ├── mod.rs               # 12 个 editor tool
│   │   ├── scene_query.rs       # get_scene_summary / list_entities / get_entity / find
│   │   ├── scene_edit.rs        # spawn / despawn / set_field / set_name / set_parent
│   │   └── scene_io.rs          # save / load / list_assets
│   └── host_bridge.rs           # EngineHostCore ↔ Agent panel 桥
├── play_world.rs                # Editor world → Play world 克隆
├── hotkey.rs                    # F5 / Ctrl+Z / Del 等
└── tools/
    ├── mod.rs
    ├── select.rs                # click 选中
    ├── move_tool.rs             # drag 移动
    ├── paint.rs                 # tilemap 笔刷
    └── gizmo.rs                 # 2D 拖动手柄
```

### 5.2 修改文件

- `crates/gearx/Cargo.toml` — 新增 deps: `egui`, `egui-wgpu`, `egui_dock`, `bevy_reflect`, `egui_extras`
- `crates/gearx/src/main.rs` (gearx-demo) → `crates/gearx/src/bin/gearx/main.rs` — 启动默认进 editor 模式
- `crates/gearx/src/engine/ecs/components/*.rs` — 11 个组件加 `#[derive(Reflect)]`:
  - TransformComponent, VelocityComponent, AccelerationComponent
  - AabbComponent, LifetimeComponent, NameComponent
  - Pool, SkillComponent, SlotComponent, StateMachine
  - SpriteComponent (enum Solid/Textured)
- `crates/gearx/src/engine/agent/dev/mod.rs` — 拆出 `EngineHostCore` (无 channel 依赖), `EngineHostServer` 改用 `EngineHostCore` 包装
- `crates/gearx/src/engine/scene/{save,load}.rs` — 加 `EditorState` 持久化 (active tabs + dock layout)

### 5.3 新增 binary

- `crates/gearx/src/bin/gearx/main.rs` (替换 gearx-demo)
- `crates/gearx/src/bin/gearx-tui/` (保留, 仍走 TCP)

### 5.4 新增测试

- `crates/gearx/tests/editor_e2e.rs` — 11 个 plan 的关键 API 集成测试

## 6. 11 个 Plan 拆解

| Plan | 模块 | 关键能力 | 测试 |
|---|---|---|---|
| **E1.1** | `editor::{mod,app,mode}` | binary 改名 + `--play` 模式 + EditorApp 状态机 | 4 |
| **E1.2** | `editor::chrome::{toolbar,status_bar}` | egui 集成 + egui_wgpu 后端 + 顶部/底部 chrome | 4 |
| **E1.3** | `editor::docking` | egui_dock + 5-区域布局 (Agent 左 / Viewport 中 / 右侧 tab / 下方 tab) + 布局持久化 | 4 |
| **E1.4** | `editor::chrome::viewport` | wgpu render-to-texture + egui ImageButton 显示 + 2D camera 控制 (pan/zoom) | 4 |
| **E1.5** | `editor::chrome::hierarchy` + `selection` | Entity tree 渲染 + click 选中 + SelectedEntity resource + Del 删除 | 6 |
| **E1.6** | `editor::chrome::inspector` + 11 组件 `derive(Reflect)` | ReflectInspector widget + SetField command + edit → CommandStack push | 8 |
| **E1.7** | `editor::chrome::asset_browser` | filesystem 扫描 + tree 渲染 + 缩略图 (sprite 128x128 thumbnail) + 拖拽到 viewport | 6 |
| **E1.8** | `editor::play_world` | Editor world 克隆为 Play world + F5 toggle + stop 时丢弃改动 (除非选择保留) | 6 |
| **E1.9** | `editor::commands` | Command trait + CommandStack + 6 个具体 command (SetField / SpawnEntity / DespawnEntity / SetParent / SetEntityName / SetSpriteRegion) + Ctrl+Z/Y 绑定 | 8 |
| **E1.10** | `editor::agent::{panel,host_bridge,tools}` | Agent 主面板 + in-process EngineHostCore + transcript UI + persona/provider 选择器 + 12 个 editor tool | 10 |
| **E1.11** | `editor::tools::{paint}` + 4 子编辑器 | Sprite / Animation / Tilemap / FontAtlas 4 个 asset editor (无 script editor) | 8 |
| **合计** | | | **68** |

**最终期望**: 86 + 68 = **154 tests pass**, clippy 干净。

## 7. Agent 工具集 (12 个)

### 7.1 类目 1 — 场景查询 (read-only, 4 个)

1. **`get_scene_summary`** → 场景名 / 实体数 / 用的 atlas / 用的 font
2. **`list_entities(filter?)`** → Entity 列表 (含 name + 组件类型)
3. **`get_entity(entity_id)`** → 完整组件 dump
4. **`find_entities_by_component(type_name)`** → 反向查询 (有 Transform 的所有 entity)

### 7.2 类目 2 — 场景编辑 (5 个, 走 CommandStack)

5. **`spawn_entity(blueprint_json)`** → 新建实体 (blueprint 是 JSON 描述组件集)
6. **`despawn_entity(entity_id)`** → 删除
7. **`set_component_field(entity_id, type, field, value)`** → 改字段
8. **`set_entity_name(entity_id, name)`** → 改名
9. **`set_parent(child_id, parent_id?)`** → 挂到 hierarchy (None 表脱挂)

### 7.3 类目 3 — 场景 IO (3 个)

10. **`save_scene(path?)`** → 写 RON
11. **`load_scene(path)`** → 打开
12. **`list_assets(pattern?)`** → 文件系统扫

### 7.4 v0.2 候选 (本期不做)

- `run_play_mode(duration?)` — 跑一段时间让 Agent 看效果
- `take_screenshot()` — 截 viewport 给 VLM
- `write_asset_text(path, content)` — 改 .ron / .json 资源

### 7.5 实现

每个工具 = `struct XxxTool; impl Tool for XxxTool { fn name() -> &str ... fn invoke(&self, args) -> Result<Json> }`, 全部放在 `engine::editor::agent::tools::*`, 启动时 `ToolRegistry::register` 12 个。

## 8. EditorApp 状态机

```
                        ┌────────┐
                        │  Boot  │
                        └───┬────┘
                            │ initialize (egui, host, dock layout)
                            ▼
              ┌─────────────────────────┐
              │       Editor            │ ◀──┐
              │  (chrome + panels)      │    │
              │  run editor_schedule    │    │
              └────────┬────────────────┘    │
                       │ F5 / click Play      │
                       ▼                       │ Esc / click Stop
              ┌─────────────────────────┐    │ (back to Editor)
              │       Playing           │    │
              │  clone world → play_w   │    │
              │  hide chrome            │    │
              │  run play_schedule      │    │
              └────────┬────────────────┘    │
                       │ F6 / click Pause     │
                       ▼                       │
              ┌─────────────────────────┐    │
              │       Paused            │ ───┘
              │  stop ECS, keep state   │
              │  show "Paused" overlay  │
              └─────────────────────────┘
```

`EditorApp` 用 enum 表达, 切换时 `app.transition_to(new_mode)`:
- Boot → Editor: 初始化成功
- Editor → Playing: 克隆 world, 隐藏 chrome
- Playing → Paused: 暂停 ECS schedule
- Paused → Editor: 销毁 play world, 恢复 chrome
- Playing → Editor: 同上, 弹出 "丢弃 / 保留改动" 对话框

## 9. Editor vs Play World 克隆策略

`bevy_ecs` 0.15 没有 first-class 的 world clone API, 用:
1. 对 editor world 的每个 entity, 在 play world 里 spawn_empty + insert 同组件
2. 排除 `EditorOnly` marker (高亮框, 选择框等)
3. Resource 用 `from_world` reflection (有 `ReflectResource`)

**性能预算**: 1000 entity < 50ms clone; 10000 entity ~ 500ms (bottleneck 待优化)

**Stop 行为**:
- 默认: 销毁 play world, 保留 editor world 不动
- 用户选 "保留改动": editor world 同步回 play world 状态
- 用户选 "保存为新 scene": 把 play world 写为新 RON 文件

## 10. 依赖 (Cargo.toml 新增)

```toml
[features]
editor = [
    "dep:egui",
    "dep:egui-wgpu",
    "dep:egui_dock",
    "dep:egui_extras",
    "dep:bevy_reflect",
]
default = ["editor"]  # editor 优先

[dependencies]
egui = "0.31"
egui-wgpu = "0.31"
egui_dock = "0.16"
egui_extras = "0.31"
bevy_reflect = "0.15"
```

## 11. 风险与缓解

| 风险 | 影响 | 缓解 |
|---|---|---|
| `bevy_reflect` 与 `#[derive(Serialize, Deserialize)]` 冲突 | E1.6 编译失败 | 加 `#[reflect(Serialize, Deserialize)]` 标志位或拆成 `ReflectFoo` 新类型 |
| `egui_wgpu` 与项目 `RenderBackend` 共享 wgpu device | E1.2 / E1.4 资源争用 | editor 启动时锁定 device, 把渲染委托给 `EngineHostCore` 的内部 `RenderBackend` |
| `EngineHostCore` 拆解破坏 TUI | TUI 不能跑 | E1.10 任务 1 拆出 `EngineHostCore`, `EngineHostServer` 改成 wrapper, TUI 走 wrapper |
| Play world 克隆慢 (>1s) | UX 卡顿 | v0.1 接受现状, v0.2 上 diff clone (只克隆 changed entity) |
| `egui_dock` layout 状态序列化 | E1.3 复杂 | 用 `egui_dock::DockState::to_json` / `from_json` (官方提供) |
| LLM 调用阻塞 egui | UI 卡死 | tokio::spawn + `mpsc::Receiver` + 每帧 poll, 流式 token 直接追加 transcript |
| Agent 工具错乱改场景 | 用户 / Agent 互相覆盖 | 所有 edit 走 `CommandStack`, Ctrl+Z undo 兜底 |

## 12. 验收汇总

```bash
# 每个 plan 完成后:
cargo test -p gearx --test editor_e2e
cargo clippy -p gearx --features editor --lib --tests

# 11 个 plan 全部完成时:
cargo test --workspace --features editor
# 期望: 86 (M2 baseline) + 68 (editor) = 154 tests pass
```

阶段定义:
- **M3 Alpha** (E1.1-E1.4): 单一 binary, 5-区域布局, Viewport 渲染
- **M3 Beta** (E1.5-E1.8): Hierarchy / Inspector / AssetBrowser / Play mode
- **M3 RC** (E1.9-E1.11): Undo/Redo / Agent 主面板 / 4 asset editor
- **v1.0** (M3 完): Editor + Agent 可用, 154 tests pass

## 13. 关联文档

- [2026-06-10-complete-2d-engine-design.md](../../specs/2026-06-10-complete-2d-engine-design.md) — 2D 引擎 6 milestone, 是 editor 的物质基础
- [2026-06-10-full-engine-roadmap.md](../../plans/2026-06-10-full-engine-roadmap.md) — 整体路线图
- [2026-06-10-m2.5-ui-state-machine.md](../../plans/2026-06-10-m2.5-ui-state-machine.md) — `AppState` 复用为 EditorApp 状态机
- AGENTS.md — feature-gate / 类型始终可见 / 双轨 stub 规则
