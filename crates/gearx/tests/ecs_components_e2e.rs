//! End-to-end test of common ECS component + system combinations.
//!
//! Mirrors a typical game loop tick:
//!   1. acceleration → velocity
//!   2. velocity → position
//!   3. lifetime despawn

use bevy_ecs::prelude::*;
use gearx::engine::ecs::{
    systems::{acceleration_system, aabb_update_system, lifetime_system, velocity_system},
    AabbComponent, AccelerationComponent, FrameTime, LifetimeComponent, TransformComponent,
    VelocityComponent,
};
use glam::Vec3;

fn make_world_with_systems() -> (World, Schedule) {
    let mut world = World::new();
    world.insert_resource(FrameTime(0.0));
    let mut schedule = Schedule::default();
    // Chain systems so they run sequentially (Bevy 0.15 default is parallel
    // for tuples, but acceleration/velocity share `VelocityComponent` and
    // must execute in order).
    schedule.add_systems(
        (
            acceleration_system,
            velocity_system,
            aabb_update_system,
            lifetime_system,
        )
            .chain(),
    );
    (world, schedule)
}

#[test]
fn accelerating_entity_moves_and_grows_aabb() {
    let (mut world, mut schedule) = make_world_with_systems();
    let entity = world
        .spawn((
            TransformComponent::default(),
            VelocityComponent(Vec3::new(0.0, 0.0, 0.0)),
            AccelerationComponent(Vec3::new(1.0, 0.0, 0.0)),
            AabbComponent::default(),
        ))
        .id();

    // Tick 1s: vel=(1,0,0), pos=(1,0,0), aabb=([0,-1,-1], [2,1,1])
    world.insert_resource(FrameTime(1.0));
    schedule.run(&mut world);

    let t = world.get::<TransformComponent>(entity).unwrap();
    assert_eq!(t.translation, Vec3::new(1.0, 0.0, 0.0));

    let v = world.get::<VelocityComponent>(entity).unwrap();
    assert_eq!(v.0, Vec3::new(1.0, 0.0, 0.0));

    let aabb = world.get::<AabbComponent>(entity).unwrap();
    assert_eq!(aabb.min, Vec3::new(0.0, -1.0, -1.0));
    assert_eq!(aabb.max, Vec3::new(2.0, 1.0, 1.0));
}

#[test]
fn timed_entity_despawns_after_lifetime() {
    let (mut world, mut schedule) = make_world_with_systems();
    let entity = world
        .spawn((
            TransformComponent::default(),
            VelocityComponent(Vec3::new(0.0, 0.0, 0.0)),
            LifetimeComponent {
                remaining: 0.5,
                total: 1.0,
            },
        ))
        .id();

    // Tick 0.3s: still alive, remaining ≈ 0.2 (use approx for f32)
    world.insert_resource(FrameTime(0.3));
    schedule.run(&mut world);
    assert!(world.get_entity(entity).is_ok());
    let remaining = world.get::<LifetimeComponent>(entity).unwrap().remaining;
    assert!(
        (remaining - 0.2).abs() < 1e-5,
        "expected ~0.2, got {remaining}"
    );

    // Tick another 0.3s: remaining = -0.1, despawned
    world.insert_resource(FrameTime(0.3));
    schedule.run(&mut world);
    assert!(world.get_entity(entity).is_err());
}
