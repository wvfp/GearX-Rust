# ENGINE MODULE

**Overview:** Core engine — game loop, ECS lifecycle, cameras, resource management, and GPU render abstraction.

## STRUCTURE
```
engine/
├── render/       # wgpu backend, pipeline builder, buffers, textures
├── platform/     # R7: platform detection, desktop (winit), android stub
├── core.rs       # GearXEngine: init, event loop, resize, frame callback (desktop only)
├── ecs.rs        # Bevy ECS components (Transform, Camera) + rotation_system
├── camera.rs     # Camera trait, PerspectiveCamera, OrthographicCamera
├── math.rs       # glam re-exports: Vec2-4, Mat4, Quat + helper fns
├── resource.rs   # ResourceManager: caching, hot-reload via notify
└── window.rs     # winit window creation helper
```

## WHERE TO LOOK
| Task | File |
|------|------|
| Add ECS system | `ecs.rs` — register via `schedule.add_systems(...)` |
| Create new camera type | `camera.rs` — impl `Camera` trait |
| Add GPU resource type | `render/buffer.rs` or `render/texture.rs` |
| Add hot-reload callback | `resource.rs` — `register_reload_callback()` |
| Change frame timing | `core.rs` — `target_frame_dt` field |
| Modify window creation | `platform/desktop.rs` — `window_attributes()` |
| Add platform-specific code | `platform/` — keep `cfg(target_os)` here |
| Add math helper | `math.rs` — wrap `glam` functions |

## CONVENTIONS
- `GearXEngine` owns `World` + `Schedule`; frame callback receives `&mut GearXEngine` + dt
- Camera types impl `Camera` trait for view/projection/position
- ECS components use `Default` impls (no mandatory fields at spawn)
- Render module types exported via `render::mod.rs` `pub use`
- `ResourceManager::start_watcher()` enables filesystem hot-reload after registering callbacks

## ANTI-PATTERNS
- `RenderBackend` stored as `Option` in `GearXEngine` — always populated after `initialize()`
- `schedule.add_systems(rotation_system)` registered in `demo.rs`, not in engine
- No ECS query in engine core — frame callback responsible for world access
