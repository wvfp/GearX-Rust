//! E2E tests for kira audio integration.

#![cfg(feature = "audio")]

use std::path::PathBuf;

use bevy_ecs::prelude::*;
use gearx::engine::audio::{audio_init_world, load_sound, AudioManager};

fn fixture_path() -> PathBuf {
    let mut p = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    p.push("tests/fixtures/audio/click.ogg");
    p
}

fn fresh_world() -> World {
    let mut world = World::new();
    let mut schedule = Schedule::default();
    schedule.add_systems(audio_init_world);
    schedule.run(&mut world);
    world
}

#[test]
fn load_sound_returns_unique_ids() {
    let mut world = fresh_world();
    let mut am = world.resource_mut::<AudioManager>();
    let id1 = load_sound(&fixture_path(), &mut am).unwrap();
    let id2 = load_sound(&fixture_path(), &mut am).unwrap();
    assert_ne!(id1, id2, "SoundId should be unique per load");
    assert_eq!(am.sounds.len(), 2);
}

#[test]
fn play_returns_handle_without_panic() {
    let mut world = fresh_world();
    let id = {
        let mut am = world.resource_mut::<AudioManager>();
        load_sound(&fixture_path(), &mut am).unwrap()
    };
    let handle = {
        let mut am = world.resource_mut::<AudioManager>();
        am.play(id)
    };
    assert_ne!(handle.0, 0, "play should return a non-zero handle");
}

#[test]
fn master_volume_clamps_to_unit_interval() {
    let mut world = fresh_world();
    let mut am = world.resource_mut::<AudioManager>();
    am.set_master_volume(2.5);
    assert_eq!(am.master_volume, 1.0, "clamp to 1.0");
    am.set_master_volume(-1.0);
    assert_eq!(am.master_volume, 0.0, "clamp to 0.0");
    am.set_master_volume(0.5);
    assert_eq!(am.master_volume, 0.5, "middle value passes through");
}

#[test]
fn muted_manager_returns_dummy_handle() {
    let mut world = fresh_world();
    let id = {
        let mut am = world.resource_mut::<AudioManager>();
        am.set_muted(true);
        load_sound(&fixture_path(), &mut am).unwrap()
    };
    let handle = {
        let mut am = world.resource_mut::<AudioManager>();
        am.play(id)
    };
    assert_eq!(handle.0, 0, "muted → dummy handle 0");
}
