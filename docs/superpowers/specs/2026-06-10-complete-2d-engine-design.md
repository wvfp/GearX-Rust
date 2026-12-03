# Complete 2D Engine Support for GearX

**Status:** Draft v0.1
**Date:** 2026-06-10
**Author:** Brainstorming session (user + assistant)

> **实现审计（2026-12-03）：** M2 的数据层与 CPU 逻辑已交付，但以下验收项在代码中仍是 stub / 未上屏，需由 [ROADMAP R2](../../ROADMAP.md) 补齐：
>
> - 贴图精灵不绘制：`render/sprite_system.rs` 跳过 textured sprite，仅纯色精灵可见；
> - 每个精灵一次 `write_buffer` + draw，批处理器只分桶不合并；
> - UI 渲染器只计数；瓦片与文字未与精灵共用渲染管线；
> - 场景序列化只覆盖 8 个组件，Sprite / Animation / StateMachine 不可序列化。

## 1. 背景与目标

GearX 当前已交付 M1.1–M1.5（Input / glTF / Scene 序列化 / Asteroids demo / 通用 ECS 业务组件），能跑两个示例 demo（[asteroids](file:///g:/Code/Rust-GearX/examples/asteroids/) + [sprite-demo](file:///g:/Code/Rust-GearX/examples/sprite-demo/)）。但距离"开发者能拿它做中等规模 2D 游戏"还差一整层：

- 没有 2D 物理（asteroids 用 AABB 占位，[roadmap 2026-06-10-full-engine-roadmap.md §M2.1](file:///g:/Code/Rust-GearX/docs/superpowers/plans/2026-06-10-full-engine-roadmap.md) 标了"完成"但 `engine::physics/` 实际不存在 → 文档与代码脱节）
- 没有音频
- 没有纹理图集 / 批渲染（每个精灵一次 draw call）/ 精灵动画
- 没有 tilemap / 字体 / 文字
- 没有 UI 框架 / 游戏状态机
- 没有引擎配置 / 窗口 resize 完整闭环 / 存档版本迁移

### 1.1 核心目标

把 GearX 补到一个开发者能做出"塔防 / 平台跳跃 / 简易 RPG 对话"这类中等规模 2D 游戏的完整可用状态，同时**不破坏 3D 路径**。

### 1.2 非目标

- 不做完整 in-engine editor（编辑器留 v0.3 后的 M3）
- 不做 3D 物理（M2.1b，本设计只定义抽象扩展位）
- 不做多人网络（M5）
- 不做移动端触屏完整支持（M4）

## 2. 设计原则

1. **横切 6 个 milestone**：每个 milestone 独立可 ship、可暂停、可验收。互依赖通过组件 / 资源耦合，不通过 schedule 顺序耦合。
2. **维度无关抽象**（用户确认的策略）：`Transform.translation: Vec3`（2D 时 `z=0`），`ColliderShape` enum 分 2D/3D variant；`MaterialHandle` 在 2D 指向 `AtlasRegion`、3D 指向 `GpuMaterial`，同一 enum 表达。
3. **feature-gate 一切新增依赖**：`physics` / `audio` / `tilemap` / `ui`（新增）/ `profiler` 等 gate。`default = []` 不变。
4. **类型始终可见，实现 feature-gated**（沿用 M1.1 风格）：`Collider` / `RigidBody` 等组件类型永远在，rapier 类型只在 `#[cfg(feature = "physics")]` 后出现。
5. **测试先行**：每个 milestone 至少 4-6 个 e2e 测试；纯 CPU 逻辑（如物理 step、tilemap 数据、动画状态机）必须不依赖 wgpu/winit，可由 `cargo test --lib` 跑通。
6. **每个 milestone 一个示例 demo**：`examples/<milestone>-demo/` workspace member，可手动 smoke 验证。

## 3. 6 个 Milestone 总览

| # | Milestone | 引擎层模块 | feature gate | 新增依赖 | e2e 测试 | 示例 demo |
|---|---|---|---|---|---|---|
| M2.1 | 2D 物理 | `engine::physics` | `physics` | `rapier2d` 0.30 (已有) | 6 | asteroids 真物理化 |
| M2.2 | 音频 | `engine::audio` | `audio` | `kira` 0.11 (已有) | 4 | `audio-demo` |
| M2.3 | 渲染增强 | `engine::render::{atlas,batcher,animation}` | (默认) | — | 6 | `animated-sprite` |
| M2.4 | 内容工具 | `engine::content::{tilemap,font,text}` | (默认) | `fontdue` 0.x (新) | 6 | `tilemap-demo` + `text-demo` |
| M2.5 | UI + 状态机 | `engine::ui` | (默认) | — | 6 | `ui-demo` |
| M2.6 | 引擎整合 | `engine::{config,error}` + 现有 core/scene 加固 | (默认) | `serde` (已有) | 6 | `resizable-demo` |
| **合计** | | | | | **34** | **6** |

> **预算**: 6 个 plan，~6000 行代码，~+34 测试（与 M1 阶段 30 测试同量级）。

## 4. Milestone 详细设计

### 4.1 M2.1 — 2D 物理 (rapier2d)

**目标**: 打开 `physics` feature 后，提供 `RigidBody` / `Collider` 组件和定步长物理 step。

**结构**:
```
crates/gearx/src/engine/physics/
├── mod.rs              # pub re-exports
├── components.rs       # RigidBody, Collider, ColliderShape, RigidBodyKind
├── world.rs            # PhysicsWorld resource, CollisionEvents
├── systems.rs          # init / sync_in / step / sync_out
└── schedule.rs         # physics_schedule() builder
```

**核心类型**:
```rust
pub struct RigidBody { pub kind: RigidBodyKind }
pub struct Collider { pub shape: ColliderShape, pub density: f32, pub restitution: f32 }
pub enum RigidBodyKind { Dynamic, Fixed }
pub enum ColliderShape {
    Ball { radius: f32 },
    Cuboid { hx: f32, hy: f32 },
    // 3D 扩展位: M2.1b 加 Ball3d / Cuboid3d / Capsule3d
}
```

**4 个 system** (chain 进 `physics_schedule`):
1. `physics_init_world` — 懒插入 `PhysicsWorld` 资源（`commands.init_resource`）
2. `physics_sync_ecs_to_rapier` — ECS `Transform.translation.xy` + `Velocity.linear.xy` → rapier body
3. `physics_step` — 60Hz 固定步长 + drain collision events 到 `CollisionEvents` resource
4. `physics_sync_rapier_to_ecs` — rapier body translation/rotation → ECS `Transform`

**3D 友好点**:
- `Transform.translation: Vec3`，2D 时 z=0；system 只读 `.xy` 写回不动 `.z`
- `VelocityComponent(Vec3)` — 2D 用 `.xy`，3D 用 `.xyz`
- `RigidBodyKind` / `ColliderShape` enum 留扩展位，M2.1b 直接加 3D 变体

**验收**:
- 6 e2e 测试: init 资源 / 自由落体 / 静止碰撞 / Fixed 不动 / collision event 触发 / despawn 清理
- asteroids demo 玩家-asteroid 碰撞从 AABB 占位换成真物理

**范围外**: 3D 物理 / joints / character controller / 物理 debug 渲染

---

### 4.2 M2.2 — 音频 (kira)

**目标**: 打开 `audio` feature 后，提供 `AudioManager` 资源 + `SoundHandle`，支持 2D 播放、音量、静音、循环。

**结构**:
```
crates/gearx/src/engine/audio/
├── mod.rs
├── handle.rs           # SoundId (newtype over u32)
├── manager.rs          # AudioManager (kira::AudioManager 包装)
├── loader.rs           # 从 assets/audio/ 加载 OGG/WAV
└── systems.rs          # 把待播放命令 flush 进 kira
```

**核心 API**:
```rust
pub struct AudioManager {
    inner: kira::AudioManager,
    pub master_volume: f32,
    pub muted: bool,
    next_id: u32,
}
impl AudioManager {
    pub fn play(&mut self, sound: SoundId) -> PlayHandle;
    pub fn play_looping(&mut self, sound: SoundId) -> PlayHandle;
    pub fn play_at(&mut self, sound: SoundId, pos: Vec3) -> PlayHandle;  // 3D 留位
    pub fn stop(&mut self, handle: PlayHandle);
    pub fn set_master_volume(&mut self, v: f32);
}
pub fn load_sound(path: &Path, manager: &mut AudioManager) -> Result<SoundId>;
```

**3D 友好点**:
- `play_at(sound, pos: Vec3)` API 已预留 — 2D 时 `pos = Vec3::ZERO`，v0.1 走 2D 路径
- v0.2 启用 3D spatialization 复用同 API
- `SoundData` 缓存，3D 同样用 `play_at`

**验收**:
- 4 e2e 测试: load OGG / 播放不 panic / master_volume 影响 / play_looping 持续到 stop
- `examples/audio-demo/`：按 SPACE 播一个短 OGG

**资源热重载**:
- 接入现有 `ResourceManager` + `notify` watcher
- v0.1 简化: 改 .ogg → 重启 demo 才生效；v0.2 接 hot-reload

**范围外**: 3D spatial 全功能 (v0.2) / 实时滤镜 (v0.3) / 流式 (v0.3)

---

### 4.3 M2.3 — 渲染增强 (texture atlas + 批渲染 + 精灵动画)

**目标**: 把"每个精灵一次 draw call"升级为"同 atlas 一次 draw call"；加精灵动画（frame-by-frame）；抽出 `MaterialHandle` 给 3D 复用。

**新增文件** (`engine::render/`):
```
render/
├── atlas.rs            # TextureAtlas, AtlasRegion, AtlasRegistry 资源
├── batcher.rs          # SpriteBatcher (按 atlas 分桶 + 一次 draw_indexed)
└── animation.rs        # AnimationClip, AnimationPlayer, AnimationState
```

**核心类型**:
```rust
// atlas.rs
pub struct AtlasRegion { pub atlas_id: AtlasId, pub uv_rect: [f32;4], pub pixel_size: (u32,u32) }
pub struct TextureAtlas {
    pub texture: wgpu::Texture, pub view: wgpu::TextureView, pub sampler: wgpu::Sampler,
    pub regions: HashMap<String, AtlasRegion>,
}

// SpriteComponent 升级为 enum 兼容旧 solid
pub enum SpriteComponent {
    Solid { position, size, color, z_order },       // 现有
    Textured { position, size, color, z_order, region: AtlasRegion, flip_x, flip_y },
}

// animation.rs
pub struct AnimationClip { pub frames: Vec<String>, pub fps: f32, pub loop_mode: LoopMode }
pub enum LoopMode { Once, Loop, PingPong }
pub struct AnimationPlayer { pub clip: AnimationClip, pub state: AnimationState, pub elapsed: f32, pub current_frame: usize }
pub enum AnimationState { Playing, Paused, Stopped }
```

**SpriteBatcher 工作流**:
1. `collect_sprites` (现成) 返回 `Vec<SpriteInstance>`,加 `region: Option<AtlasRegion>` 字段
2. `batcher.partition_by_atlas()` 按 `atlas_id` 分桶
3. 每个桶：一次 `set_pipeline` + 一次 `set_bind_group` + N 次 `draw` (v0.1 退路)
4. v0.2 上 instanced (compute / instanced draw)

**3D 友好点**:
- `MaterialHandle` enum: 2D 指向 `AtlasRegion`, 3D 指向 `GpuMaterial { pbr_uniform, texture_binding }`
- `AnimationPlayer` 是 generic 状态机 — sprite frame 数组 vs 3D skeleton bone 变换数组共用一套 `tick` 逻辑

**验收**:
- 6 e2e 测试: AtlasRegion UV 计算 / 同 atlas 100 精灵分桶正确 / 不同 atlas 自动分桶 / AnimationClip frame 推进 / 循环模式 / 暂停恢复
- asteroids 24 asteroid 改用单 atlas, 1 draw call/帧
- `examples/animated-sprite/`: 1 个走 4 帧 walk cycle 的角色

**范围外**: GPU instanced (v0.2) / GPU compute particle (M2.4) / 骨骼蒙皮 (M2.3 留口子, 落地在 M3.x)

---

### 4.4 M2.4 — 内容工具 (tilemap + 字体/文字)

**目标**: 2D 游戏的两个核心内容层 — tilemap 渲染 + 文字渲染。两者都基于 M2.3 的 `TextureAtlas`。

**结构**:
```
crates/gearx/src/engine/content/
├── mod.rs
├── tilemap/
│   ├── data.rs         # Tilemap, TileLayer, Tile
│   ├── chunk.rs        # TilemapChunk (16x16 渲染单位)
│   ├── render.rs       # TilemapRenderer
│   └── loader.rs       # 加载 .tmap (自研 JSON)
├── font/
│   ├── atlas.rs        # FontAtlas (fontdue rasterize + GPU upload)
│   ├── glyph.rs        # GlyphInfo (advance, bearing, uv_rect)
│   └── loader.rs       # 从 .ttf / .otf 加载
└── text/
    ├── component.rs    # TextComponent
    └── render.rs       # TextRenderer
```

**核心类型**:
```rust
// tilemap/data.rs
pub struct Tile { pub id: u32, pub solid: bool }    // solid 给 AABB 碰撞用
pub struct TileLayer { pub tiles: Vec<Tile>, pub width: u32, pub height: u32, pub tile_size: (u32,u32) }
pub struct Tilemap { pub layers: Vec<TileLayer>, pub atlas: AtlasId, pub tile_size_world: f32 }
pub struct TilemapChunk { pub tilemap: Handle<Tilemap>, pub layer: usize, pub chunk_x: i32, pub chunk_y: i32, pub tiles: Vec<Tile> }

// text/component.rs
pub struct TextComponent { pub content: String, pub font: Handle<Font>, pub size_px: f32, pub color: [f32;4], pub align: TextAlign }
pub enum TextAlign { Left, Center, Right }
```

**FontAtlas 工作流**:
1. `FontAtlas::load(path_to_ttf, &device, &queue, size_px_range)` — 启动时预热
2. 遇新字符 → fontdue rasterize → 写 atlas → GPU upload
3. 后续 → 查 atlas 拿 `GlyphInfo`
4. `TextRenderer` 按字形 quad 排版

**Tilemap 渲染**:
- chunk = 16x16 = 256 瓦片 → v0.1 退路 256 次 `draw_indexed`；v0.2 上 instanced
- `TilemapRenderer::draw_chunk(chunk, camera)` 内部：tile 坐标 → 世界坐标 → 查 atlas uv → per-quad 颜色 → draw call

**3D 友好点**:
- `Tile.id: u32` 抽象，2D 用 id 查 2D atlas，3D 用 id 选 3D mesh（走 `MaterialHandle` 同一 enum）
- `FontAtlas` 是 GPU 资源，3D 文字 (skybox 字) 共享
- `TextComponent` 屏幕位置 (HUD) 或 3D 位置 (世界) 都行

**验收**:
- 6 e2e 测试: Tilemap 加载 / chunk 切片 / solid 瓦片 AABB / FontAtlas rasterize / 字符串排版 / TextComponent 渲染 (mock backend)
- `examples/tilemap-demo/`: 10x10 地图，玩家 WASD 走，撞 solid 墙停下 (用 AABB，不需 M2.1)
- `examples/text-demo/`: 5 行字，不同 size/align/color

**范围外**: TMX 完整支持 (Tiled 全特性 v0.3) / SDF signed distance (v0.2) / rich text (v0.3) / 动态字体子集化 (v0.2)

---

### 4.5 M2.5 — UI + 游戏状态机

**目标**: 基础 UI 组件（Button/Label/Slider/Panel）+ 引擎级 `AppStateMachine`，让"主菜单→游玩→暂停→GameOver"开箱即用。

**结构**:
```
crates/gearx/src/engine/ui/
├── mod.rs
├── component.rs        # UiNode trait, UiButton, UiLabel, UiSlider, UiPanel
├── layout.rs           # UiAnchor + Rect
├── theme.rs            # UiTheme (颜色/字体/间距)
├── event.rs            # UiEvent (Click | Hover | ValueChange)
├── render.rs           # UiRenderer (走 sprite pipeline + text 组件)
└── state.rs            # AppState, AppStateMachine, AppStateTransition
```

**核心类型**:
```rust
pub enum AppState { Loading, MainMenu, Playing, Paused, GameOver, Settings, Quit }
pub struct AppStateMachine {
    pub current: AppState,
    pub transitions: Vec<AppStateTransition>,   // (from, to, event)
}
pub struct UiButton { pub text: TextComponent, pub on_click: Box<dyn FnMut(&mut World) + Send> }
pub struct UiLabel { pub text: TextComponent, pub anchor: UiAnchor, pub size: Vec2 }
pub struct UiPanel { pub children: Vec<Entity>, pub bg_color: [f32;4], pub padding: f32 }
```

**UiNode trait**:
```rust
pub trait UiNode: Component {
    fn layout(&self, theme: &UiTheme) -> Rect;
    fn render(&self, ui: &UiRenderer, theme: &UiTheme, area: Rect);
}
```

**UiEvent 流**:
- UiButton 监听 click → emit `UiEvent::Click` → `AppStateMachine` 决定 transition
- 例: `MainMenu.click("Start") → AppState::Playing`

**3D 友好点**:
- UI 是 overlay pass（3D 场景画完后再画）
- `UiButton.on_click` 是 `Box<dyn FnMut>` — 业务回调里 2D/3D 实体皆可

**验收**:
- 6 e2e 测试: UiLayout 锚定 / UiButton click 触发回调 / UiPanel 子节点排版 / AppState 转换合法性 / 转换触发事件流 / UiLabel 文本对齐
- `examples/ui-demo/`: main menu (3 button + 1 label + 1 panel 背景)

**范围外**: 拖拽 / 富文本 / IME 输入 / 主题切换 (v0.2)

---

### 4.6 M2.6 — 引擎整合 (resize + 配置 + 存档迁移 + 错误恢复)

**目标**: 把前 5 个 milestone 缝成"真正能发布给开发者"的引擎基础层。

**新增 / 修改**:
```
engine/
├── core.rs             # 加 WindowEvent::Resized 完整 handler
├── config.rs           # 新增: EngineConfig, WindowConfig, AudioConfig, RenderConfig
├── error.rs            # 新增: PanicHook, ErrorPage
└── scene/
    ├── save.rs         # 加 schema_version 字段
    └── load.rs         # 加 SceneMigrator trait 链式迁移
```

**核心类型**:
```rust
pub struct EngineConfig {
    pub window: WindowConfig,    // title / size / fullscreen / resizable
    pub audio: AudioConfig,      // master_volume / muted
    pub render: RenderConfig,    // vsync / msaa / target_fps
    pub assets_root: PathBuf,
}
pub trait SceneMigrator {
    fn from_version(&self, v: u32, data: Scene) -> Result<Scene>;
}
```

**关键能力**:

1. **Window resize 完整闭环**:
   - `WindowEvent::Resized(new_size)` → `backend.resize(new_size)` (现成) + `camera.set_aspect(new_aspect)`
   - `OrthographicCamera` 暴露 `set_aspect(w, h)`，sprite 跟着重排
   - `PerspectiveCamera` 已有 `set_aspect`

2. **配置加载**: `EngineConfig::load("engine.toml")` → 启动时应用到 engine

3. **存档版本迁移**:
   - `Scene { schema_version: u32, ... }`
   - 加载 v1 → 走 `Migrator1to2` → 写回 v2
   - 未来 v3 / v4 同理链式

4. **Panic hook**: panic 时 dump `{frame, fps, entity_count, last_event}` 到 stderr

5. **全屏切换**: `engine.toggle_fullscreen()`

**3D 友好点**:
- `RenderConfig` 字段预留 `sample_count: u32`, `depth_format: Option<...>`
- `SceneMigrator` 是 trait，3D 字段新增走 enum variant

**验收**:
- 6 e2e 测试: Config 加载 toml / WindowConfig 默认值 / Scene v1→v2 迁移 / 迁移失败拒绝 / panic hook 触发 / 全屏 API 不 panic
- `examples/resizable-demo/`: 拉窗口 sprite 跟着重排 + 退出后存档 reload

**范围外**: 热重载整个 World (v0.2) / Live reload config (v0.2) / 错误页 GUI (v0.2)

---

## 5. 风险与缓解

| 风险 | 影响 | 缓解 |
|---|---|---|
| rapier2d 0.33.0 API 与 plan 不符 | M2.1 延期 | plan Task 1 先 cargo check 跑通 skeleton |
| kira 在 Android 上的 cpal 后端 | M2.2 失败 | Android 端 v0.1 走 stub, v0.2 解决 |
| fontdue 多线程 rasterize 锁 | M2.4 性能 | v0.1 单线程足够, 加 Mutex 留位 |
| M2.5 UiButton Box<dyn FnMut> + ECS | borrow checker 复杂 | 借鉴 bevy_ecs 的 SystemParam 模式, 必要时改 enum dispatch |
| M2.6 Scene 迁移破坏旧 demo | 旧 demo 不可用 | 迁移器双向 + 保留旧 schema 至少 1 minor |
| 6 个 plan 串行做未排期 | 长期拖延 | 每个 plan 独立可 ship, 任何 milestone 完成即停 |

## 6. 验收汇总

```bash
# 每个 milestone 完成时:
cargo test -p gearx --lib -p <demo-crate>
cargo clippy --workspace --lib --tests -- -D warnings

# M2 全部完成时:
cargo test --workspace --features physics,audio
# 期望: 154 (M1) + 6 (M2.1) + 4 (M2.2) + 6 (M2.3) + 6 (M2.4) + 6 (M2.5) + 6 (M2.6) = ~188 tests pass
```

阶段定义：
- **Alpha** (M1 完): 能跑 asteroids demo，加载 glTF，存读场景
- **Beta** (M2 完): 物理/音频/动画/特效/内容/UI 全开，~188 tests pass
- **RC** (M4–M5 完): Win/Linux/Android 都能 build
- **v1.0** (M6–M8 完): 性能基线 + 文档 + CI 绿

## 7. 关联文档

- 总路线图: [2026-06-10-full-engine-roadmap.md](../../plans/2026-06-10-full-engine-roadmap.md) — M2 是路线图的一部分
- 已 archived 但代码未实现的 M2.1 草案: [archive/2026-06-10-m2.1-rapier2d-physics.md](../../plans/archive/2026-06-10-m2.1-rapier2d-physics.md) — 本 spec 用其设计思路但代码从零开始
- AGENTS.md: 项目惯例（feature-gate / 类型始终可见 / 双轨 stub）
