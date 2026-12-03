//! R1 acceptance: a window-less `EngineRuntime` drives complete frames.
//!
//! No GPU / window is created here — this is the headless frontend the
//! roadmap calls for.

use bevy_ecs::prelude::*;
use gearx::engine::runtime::{EngineRuntime, FramePhase};

#[derive(Resource, Default)]
struct Log(Vec<&'static str>);

#[test]
fn three_headless_frames_run_phases_in_order() {
    let mut rt = EngineRuntime::new();
    rt.world_mut().insert_resource(Log::default());

    rt.add_systems(FramePhase::Input, |mut log: ResMut<Log>| {
        log.0.push("input")
    });
    rt.add_systems(FramePhase::PreUpdate, |mut log: ResMut<Log>| {
        log.0.push("pre")
    });
    rt.add_systems(FramePhase::FixedUpdate, |mut log: ResMut<Log>| {
        log.0.push("fixed")
    });
    rt.add_systems(FramePhase::Update, |mut log: ResMut<Log>| {
        log.0.push("update")
    });
    rt.add_systems(FramePhase::PostUpdate, |mut log: ResMut<Log>| {
        log.0.push("post")
    });
    rt.add_systems(FramePhase::Extract, |mut log: ResMut<Log>| {
        log.0.push("extract")
    });

    for _ in 0..3 {
        rt.tick_with_dt(1.0 / 60.0);
    }

    // Three frames, each with exactly one fixed tick.
    let expected: Vec<&str> =
        std::iter::repeat_n(["input", "pre", "fixed", "update", "post", "extract"], 3)
            .flatten()
            .collect();
    assert_eq!(rt.world().resource::<Log>().0, expected);
    assert_eq!(rt.time().frame_count, 3);
}

#[cfg(all(feature = "physics", feature = "agent-module"))]
#[test]
fn runtime_fixed_update_steps_physics_module() {
    use gearx::engine::ecs::TransformComponent;
    use gearx::engine::physics::{RigidBody, RigidBodyKind};
    use glam::Vec3;

    let mut rt = EngineRuntime::new();
    rt.install_module(std::sync::Arc::new(gearx::engine::physics::PhysicsModule));
    assert!(
        rt.has_module(&gearx::engine::kernel::module::ModuleId_const(
            "gearx/physics"
        ))
    );

    let entity = rt
        .world_mut()
        .spawn((
            TransformComponent {
                translation: Vec3::new(0.0, 10.0, 0.0),
                ..Default::default()
            },
            RigidBody {
                kind: RigidBodyKind::Dynamic,
            },
        ))
        .id();

    // 1 second of simulated time at 60 Hz.
    for _ in 0..60 {
        rt.tick_with_dt(1.0 / 60.0);
    }

    let y = rt
        .world()
        .entity(entity)
        .get::<TransformComponent>()
        .expect("entity still alive")
        .translation
        .y;
    assert!(y < 9.5, "body must fall under gravity, got y={y}");
}
