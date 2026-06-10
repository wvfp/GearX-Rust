//! Resizable demo: shows the M2.6 engine-integration pieces wiring up
//! without a real GPU/window.
//!
//! What's exercised:
//!   * `install_panic_hook` — installed exactly once, idempotent.
//!   * `EngineConfig::load` — reads `engine.toml` if present, falls
//!     back to `EngineConfig::default()`.
//!   * `CameraComponent::set_aspect` — driven by the resize handler
//!     in the real engine. We invoke it directly here to show that
//!     2D orthographic cameras re-derive their projection bounds on
//!     aspect change.
//!   * `LastEngineState` — written through and snapshotted, so a
//!     panic anywhere later would dump the most recent frame /
//!     entity / last-event info.
//!
//! Press Enter to quit.

use bevy_ecs::prelude::*;
use glam::Vec3;

use gearx::engine::config::EngineConfig;
use gearx::engine::ecs::{CameraComponent, CameraType, OrthographicParams, TransformComponent};
use gearx::engine::error::{install_panic_hook, last_state};

fn main() -> anyhow::Result<()> {
    // 1. Panic hook — idempotent. A crash here would dump the
    //    LastEngineState snapshot to stderr before unwinding.
    install_panic_hook();

    // 2. Config — load if the file exists, otherwise default.
    let cfg = EngineConfig::load(&std::path::PathBuf::from("engine.toml")).unwrap_or_default();
    println!(
        "resizable-demo: window={}x{} fullscreen={} target_fps={} msaa={}x",
        cfg.window.width,
        cfg.window.height,
        cfg.window.fullscreen,
        cfg.render.target_fps,
        cfg.render.msaa_samples,
    );

    // 3. Build a minimal world with one camera + a couple of entities.
    let mut world = World::new();
    world.insert_resource(cfg.clone());

    let cam_entity = world
        .spawn(CameraComponent {
            camera_type: CameraType::Orthographic(OrthographicParams {
                left: -1.0,
                right: 1.0,
                bottom: -1.0,
                top: 1.0,
                near: 0.1,
                far: 100.0,
            }),
            aspect: cfg.window.width as f32 / cfg.window.height.max(1) as f32,
        })
        .id();

    world.spawn(TransformComponent {
        translation: Vec3::new(0.0, 0.0, 0.0),
        ..Default::default()
    });
    world.spawn(TransformComponent {
        translation: Vec3::new(1.0, 2.0, 3.0),
        ..Default::default()
    });
    world.spawn(TransformComponent {
        translation: Vec3::new(-1.0, -2.0, 0.5),
        ..Default::default()
    });

    println!(
        "resizable-demo: spawned {} user entities (1 camera + 3 transforms)",
        gearx::engine::scene::count_user_entities(&world)
    );

    // 4. Simulate a resize from the original window to a wider
    //    viewport and re-derive the camera aspect. This is exactly
    //    what the real engine's `apply_pending_resize` does.
    let new_w: u32 = cfg.window.width * 2;
    let new_h: u32 = cfg.window.height;
    let new_aspect = new_w as f32 / new_h.max(1) as f32;
    {
        let mut cam = world.get_mut::<CameraComponent>(cam_entity).unwrap();
        cam.set_aspect(new_aspect);
    }
    let cam = world.get::<CameraComponent>(cam_entity).unwrap();
    println!(
        "resizable-demo: simulated resize to {new_w}x{new_h} -> camera aspect = {:.3}",
        cam.aspect
    );

    // 5. Tag the engine-state mirror so a panic would name the event.
    {
        let mut s = last_state();
        s.frame = 1;
        s.fps = 0.0;
        s.entity_count = gearx::engine::scene::count_user_entities(&world) as u32;
        s.last_event = format!("Resized {new_w}x{new_h}");
    }
    println!(
        "resizable-demo: last_engine_state = {}",
        last_state().snapshot()
    );

    println!("(press Enter to quit)");
    let mut s = String::new();
    std::io::stdin().read_line(&mut s)?;
    Ok(())
}
