//! E2E tests for the M2.6 engine-integration milestone.
//!
//! CPU-only — no GPU / window required. Covers:
//!   1. `EngineConfig` TOML round-trip
//!   2. `EngineConfig` defaults
//!   3. `install_panic_hook` idempotency
//!   4. `LastEngineState::snapshot` formatting
//!   5. `Scene` save/load round-trip (exercises the migrator)
//!   6. `SceneMigrator` v1 → CURRENT upgrade
//!   7. `CameraComponent::set_aspect` round-trip
//!   8. `count_user_entities` filters Bevy's resource entity

use bevy_ecs::prelude::*;
use gearx::engine::config::{
    AssetsConfig, AudioConfig, EngineConfig, RenderConfig, WindowConfig,
};
use gearx::engine::ecs::{CameraComponent, CameraType, OrthographicParams, TransformComponent};
use gearx::engine::error::{install_panic_hook, last_state, LastEngineState};
use gearx::engine::scene::{
    count_user_entities, load_from_string, migrate_to_current, save_to_string, Scene,
    CURRENT_SCHEMA_VERSION,
};
use std::path::PathBuf;

fn tempdir() -> PathBuf {
    let mut p = std::env::temp_dir();
    p.push(format!("gearx-m26-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&p).unwrap();
    p
}

#[test]
fn config_round_trip_toml() {
    let dir = tempdir();
    let path = dir.join("engine.toml");
    let cfg = EngineConfig {
        window: WindowConfig {
            title: "Test".into(),
            width: 1024,
            height: 768,
            fullscreen: false,
            resizable: true,
        },
        audio: AudioConfig {
            master_volume: 0.5,
            muted: false,
        },
        render: RenderConfig {
            vsync: false,
            msaa_samples: 4,
            target_fps: 144,
        },
        assets: AssetsConfig {
            root: PathBuf::from("./assets"),
        },
    };
    cfg.save(&path).unwrap();
    let loaded = EngineConfig::load(&path).unwrap();
    assert_eq!(loaded.window.title, "Test");
    assert_eq!(loaded.render.target_fps, 144);
    assert_eq!(loaded.audio.master_volume, 0.5);
    assert_eq!(loaded.window.width, 1024);
    assert_eq!(loaded.window.height, 768);
    assert!(!loaded.render.vsync);
    assert_eq!(loaded.render.msaa_samples, 4);
    assert_eq!(loaded.assets.root, PathBuf::from("./assets"));
}

#[test]
fn config_default_is_sensible() {
    let cfg = EngineConfig::default();
    assert_eq!(cfg.window.width, 1280);
    assert_eq!(cfg.window.height, 720);
    assert!(!cfg.window.fullscreen);
    assert!(cfg.window.resizable);
    assert!(cfg.render.vsync);
    assert_eq!(cfg.render.target_fps, 60);
    assert_eq!(cfg.audio.master_volume, 1.0);
    assert!(!cfg.audio.muted);
}

#[test]
fn install_panic_hook_is_idempotent() {
    // Calling twice must not double-install or recurse. If a prior
    // test in the same process already installed the hook, this still
    // is a no-op (the inner AtomicBool is the gate).
    install_panic_hook();
    install_panic_hook();
    // If we reach here, no infinite recursion / no crash.
}

#[test]
fn last_engine_state_snapshot_string() {
    let s = LastEngineState {
        frame: 42,
        fps: 60.0,
        entity_count: 7,
        last_event: "Tick".into(),
    };
    let snap = s.snapshot();
    assert!(snap.contains("frame=42"));
    assert!(snap.contains("fps=60.0"));
    assert!(snap.contains("entities=7"));
    assert!(snap.contains("Tick"));
}

#[test]
fn last_state_singleton_round_trip() {
    // Sanity: writing through the singleton must be visible to a
    // second reader. (This is the same behaviour `GearXEngine` relies
    // on for its panic dump.)
    {
        let mut s = last_state();
        s.frame = 1000;
        s.last_event = "from-test".into();
    }
    {
        let s = last_state();
        assert_eq!(s.frame, 1000);
        assert_eq!(s.last_event, "from-test");
    }
    // Reset to a clean state so other tests aren't surprised.
    {
        let mut s = last_state();
        s.frame = 0;
        s.last_event.clear();
    }
}

#[test]
fn scene_save_load_roundtrip_with_migrator() {
    let mut world = World::new();
    world.spawn(TransformComponent::default());

    let s = save_to_string(&world, "level1").expect("save");
    let loaded = load_from_string(&s).expect("load");
    assert_eq!(loaded.version, CURRENT_SCHEMA_VERSION);
    assert_eq!(loaded.name, "level1");
    assert_eq!(loaded.entities.len(), 1);
}

#[test]
fn scene_migrator_upgrades_v1_to_current() {
    let v1 = Scene {
        version: 1, // explicitly old
        name: "old_level".into(),
        entities: vec![],
    };
    let v2 = migrate_to_current(v1).unwrap();
    assert_eq!(
        v2.version, CURRENT_SCHEMA_VERSION,
        "v1 should migrate to CURRENT_SCHEMA_VERSION"
    );
}

#[test]
fn camera_set_aspect_updates_value() {
    let mut world = World::new();
    let id = world
        .spawn(CameraComponent {
            camera_type: CameraType::Orthographic(OrthographicParams {
                left: -1.0,
                right: 1.0,
                bottom: -1.0,
                top: 1.0,
                near: 0.1,
                far: 100.0,
            }),
            aspect: 1.0,
        })
        .id();

    // Resize to 16:9.
    {
        let mut q = world.query::<&mut CameraComponent>();
        let mut cam = q.get_mut(&mut world, id).unwrap();
        cam.set_aspect(16.0 / 9.0);
    }
    let cam = world.get::<CameraComponent>(id).unwrap();
    assert!((cam.aspect - 16.0 / 9.0).abs() < 1e-5);

    // Aspect must be clamped to a positive value (negative or zero
    // would later poison the projection matrix).
    {
        let mut q = world.query::<&mut CameraComponent>();
        let mut cam = q.get_mut(&mut world, id).unwrap();
        cam.set_aspect(-2.0);
    }
    let cam = world.get::<CameraComponent>(id).unwrap();
    assert!(cam.aspect > 0.0);
}

#[test]
fn count_user_entities_excludes_resource_entity() {
    let mut world = World::new();
    // Bevy 0.16+ always allocates an implicit "resource entity" to
    // host the Resources table; it has no user components and must
    // be excluded from this count.
    assert_eq!(count_user_entities(&world), 0);

    world.spawn(TransformComponent::default());
    world.spawn(TransformComponent::default());
    world.spawn(CameraComponent::default());

    assert_eq!(count_user_entities(&world), 3);
}
