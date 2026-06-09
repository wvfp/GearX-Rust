//! End-to-end test of the Asteroids demo world construction.
//!
//! These tests do NOT touch wgpu/winit — they verify the pure CPU
//! world layout: 1 player + N asteroids, each with the right components.

use bevy_ecs::prelude::*;
use gearx::engine::demo::asteroids::{spawn_initial_world, NUM_ASTEROIDS, PLAYER_NAME};
use gearx::engine::ecs::{
    FrameTime, LifetimeComponent, NameComponent, TransformComponent, VelocityComponent,
};

#[test]
fn spawn_creates_player_and_n_asteroids() {
    let (world, _) = spawn_initial_world(0xA57E01D5);
    let total = world.iter_entities().count();
    assert_eq!(total, 1 + NUM_ASTEROIDS);
}

#[test]
fn player_has_expected_components_and_name() {
    let (mut world, _) = spawn_initial_world(0);
    let mut found = 0;
    let mut q = world.query::<(&NameComponent, &TransformComponent)>();
    for (n, _t) in q.iter(&world) {
        if n.0 == PLAYER_NAME {
            found += 1;
        }
    }
    assert_eq!(found, 1, "exactly one entity named `{PLAYER_NAME}`");
}

#[test]
fn every_asteroid_has_velocity_and_lifetime() {
    let (mut world, _) = spawn_initial_world(42);
    let total = world.iter_entities().count();
    let mut count_with_vel = 0;
    for _ in world.query::<&VelocityComponent>().iter(&world) {
        count_with_vel += 1;
    }
    let mut count_with_life = 0;
    for _ in world.query::<&LifetimeComponent>().iter(&world) {
        count_with_life += 1;
    }
    // Player does not have Velocity; asteroids do.
    assert_eq!(count_with_vel, total - 1);
    assert_eq!(count_with_life, total - 1);
}

use gearx::engine::demo::asteroids::asteroid_schedule;

#[test]
fn velocity_system_advances_asteroid_translation() {
    let (mut world, _) = spawn_initial_world(0);
    world.insert_resource(FrameTime(1.0));
    let mut schedule = asteroid_schedule();
    // Snapshot first asteroid translation (skip player at index 0).
    let before: glam::Vec3 = {
        let mut q = world.query::<&TransformComponent>();
        let mut iter = q.iter(&world);
        iter.next(); // player
        iter.next().unwrap().translation
    };
    schedule.run(&mut world);
    let after: glam::Vec3 = {
        let mut q = world.query::<&TransformComponent>();
        let mut iter = q.iter(&world);
        iter.next();
        iter.next().unwrap().translation
    };
    // Either the asteroid moved OR it wrapped (rare with this seed).
    // Both cases mean SOMETHING happened.
    let delta = (after - before).length();
    assert!(delta > 0.0 || after == -before, "asteroid did not move");
}

#[test]
fn spin_system_advances_rotation() {
    let (mut world, _) = spawn_initial_world(0);
    let mut schedule = asteroid_schedule();
    let before = {
        let mut q = world.query_filtered::<&TransformComponent, bevy_ecs::query::With<LifetimeComponent>>();
        q.iter(&world).next().unwrap().rotation
    };
    schedule.run(&mut world);
    let after = {
        let mut q = world.query_filtered::<&TransformComponent, bevy_ecs::query::With<LifetimeComponent>>();
        q.iter(&world).next().unwrap().rotation
    };
    assert_ne!(before, after, "asteroid should have rotated");
}

use gearx::engine::scene::{apply_to_world, load_from_string, save_to_string};

#[test]
fn asteroid_world_round_trips_via_scene() {
    let (mut world, _) = spawn_initial_world(0xC0FFEE);
    let mut schedule = asteroid_schedule();
    for _ in 0..3 {
        schedule.run(&mut world);
    }

    let ron = save_to_string(&world, "asteroids").expect("save");
    assert!(ron.contains("asteroids"));

    let scene = load_from_string(&ron).expect("load");
    let mut world2 = World::new();
    apply_to_world(&mut world2, &scene);

    let n1 = world.iter_entities().count();
    let n2 = world2.iter_entities().count();
    assert_eq!(n1, n2, "entity count differs after round-trip");

    let mut names1: Vec<String> = world
        .query::<&NameComponent>()
        .iter(&world)
        .map(|n| n.0.clone())
        .collect();
    let mut names2: Vec<String> = world2
        .query::<&NameComponent>()
        .iter(&world2)
        .map(|n| n.0.clone())
        .collect();
    names1.sort();
    names2.sort();
    assert_eq!(names1, names2, "name set differs after round-trip");
}
