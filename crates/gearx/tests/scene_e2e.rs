//! End-to-end test of the RON scene serializer:
//!   - build a world with all registered 2D component types
//!   - save to RON string
//!   - parse back via `load_from_string`
//!   - apply to a fresh world
//!   - assert every component round-tripped correctly
//!
//! Plus a few narrower tests:
//!   - empty world round-trips to an empty `Scene`
//!   - unsupported version is rejected
//!   - file round-trip via `tempfile::tempdir`

use bevy_ecs::prelude::*;
use gearx::engine::ecs::{
    AabbComponent, AccelerationComponent, CameraComponent, CameraType, LifetimeComponent,
    NameComponent, OrthographicParams, TransformComponent, VelocityComponent,
};
use gearx::engine::scene::{
    apply_to_world, load, load_from_string, save, save_to_string, SceneError, SCENE_FORMAT_VERSION,
};
use glam::{Quat, Vec2, Vec3};

fn make_populated_world() -> (World, [Entity; 4]) {
    let mut world = World::new();
    let e0 = world
        .spawn((
            TransformComponent {
                translation: Vec3::new(1.0, 2.0, 3.0),
                rotation: Quat::IDENTITY,
                scale: Vec3::ONE,
            },
            VelocityComponent(Vec3::new(0.5, 0.0, 0.0)),
            NameComponent("player".into()),
        ))
        .id();
    let e1 = world
        .spawn((
            TransformComponent::default(),
            AccelerationComponent(Vec3::new(0.0, -9.8, 0.0)),
            LifetimeComponent {
                remaining: 2.0,
                total: 5.0,
            },
        ))
        .id();
    let e2 = world
        .spawn((
            TransformComponent::default(),
            AabbComponent {
                min: Vec3::splat(-1.0),
                max: Vec3::splat(1.0),
            },
        ))
        .id();
    let e3 = world
        .spawn((CameraComponent {
            camera_type: CameraType::Orthographic(OrthographicParams {
                left: -10.0,
                right: 10.0,
                bottom: -10.0,
                top: 10.0,
                near: 0.1,
                far: 100.0,
            }),
            aspect: 1280.0 / 720.0,
        },))
        .id();
    (world, [e0, e1, e2, e3])
}

#[test]
fn round_trip_preserves_every_component() {
    let (world, _) = make_populated_world();
    let ron = save_to_string(&world, "test_scene").expect("save");

    // File must be non-trivial
    assert!(ron.contains("test_scene"));
    assert!(ron.contains("Transform"));
    assert!(ron.contains("Velocity"));

    let scene = load_from_string(&ron).expect("load");
    assert_eq!(scene.name, "test_scene");
    assert_eq!(scene.version, SCENE_FORMAT_VERSION);
    assert_eq!(scene.entities.len(), 4);

    // Apply to a fresh world.
    let mut world2 = World::new();
    apply_to_world(&mut world2, &scene);

    // Count components
    let mut transforms = 0;
    let mut velocities = 0;
    let mut accels = 0;
    let mut lifetimes = 0;
    let mut aabbs = 0;
    let mut names = 0;
    let mut cameras = 0;
    for _ in world2.query::<&TransformComponent>().iter(&world2) {
        transforms += 1;
    }
    for _ in world2.query::<&VelocityComponent>().iter(&world2) {
        velocities += 1;
    }
    for _ in world2.query::<&AccelerationComponent>().iter(&world2) {
        accels += 1;
    }
    for _ in world2.query::<&LifetimeComponent>().iter(&world2) {
        lifetimes += 1;
    }
    for _ in world2.query::<&AabbComponent>().iter(&world2) {
        aabbs += 1;
    }
    for _ in world2.query::<&NameComponent>().iter(&world2) {
        names += 1;
    }
    for _ in world2.query::<&CameraComponent>().iter(&world2) {
        cameras += 1;
    }
    assert_eq!(transforms, 3, "Transform: 3 of 4 entities");
    assert_eq!(velocities, 1);
    assert_eq!(accels, 1);
    assert_eq!(lifetimes, 1);
    assert_eq!(aabbs, 1);
    assert_eq!(names, 1);
    assert_eq!(cameras, 1);
}

#[test]
fn round_trip_preserves_sprites() {
    use gearx::engine::ecs::components::SpriteComponent;
    use gearx::engine::scene::count_user_entities;

    let mut world = World::new();
    world.spawn((
        NameComponent("hero".into()),
        SpriteComponent::solid(Vec2::new(1.0, 2.0), Vec2::new(3.0, 4.0), [0.1, 0.2, 0.3]),
    ));

    let ron = save_to_string(&world, "sprites").unwrap();
    assert!(ron.contains("Sprite"));
    let scene = load_from_string(&ron).unwrap();

    let mut world2 = World::new();
    apply_to_world(&mut world2, &scene);
    assert_eq!(count_user_entities(&world2), 1);

    let sprite = world2
        .iter_entities()
        .find_map(|e| e.get::<SpriteComponent>().cloned())
        .expect("sprite survived round-trip");
    match sprite {
        SpriteComponent::Solid {
            position,
            size,
            color,
            ..
        } => {
            assert_eq!(position, Vec2::new(1.0, 2.0));
            assert_eq!(size, Vec2::new(3.0, 4.0));
            assert_eq!(color, [0.1, 0.2, 0.3, 1.0]);
        }
        _ => panic!("expected a solid sprite"),
    }
}

#[test]
fn round_trip_preserves_component_values() {
    let (world, _) = make_populated_world();
    let ron = save_to_string(&world, "values").unwrap();
    let scene = load_from_string(&ron).unwrap();

    let mut world2 = World::new();
    apply_to_world(&mut world2, &scene);

    // Find the entity with the velocity and check its value.
    let mut found_vel = None;
    for v in world2.query::<&VelocityComponent>().iter(&world2) {
        found_vel = Some(v.0);
    }
    assert_eq!(found_vel, Some(Vec3::new(0.5, 0.0, 0.0)));

    // Lifetime value
    let mut found_lt = None;
    for lt in world2.query::<&LifetimeComponent>().iter(&world2) {
        found_lt = Some((lt.remaining, lt.total));
    }
    assert_eq!(found_lt, Some((2.0, 5.0)));

    // Name string
    let mut found_name = None;
    for n in world2.query::<&NameComponent>().iter(&world2) {
        found_name = Some(n.0.clone());
    }
    assert_eq!(found_name, Some("player".to_string()));
}

#[test]
fn empty_world_round_trips() {
    let world = World::new();
    let ron = save_to_string(&world, "empty").unwrap();
    let scene = load_from_string(&ron).unwrap();
    assert_eq!(scene.name, "empty");
    assert!(scene.entities.is_empty());

    let mut world2 = World::new();
    apply_to_world(&mut world2, &scene);
    // No **user** entities were spawned. bevy_ecs >= 0.16 allocates an
    // implicit "resource entity" that is NOT a user entity, so we count
    // only entities carrying at least one of our registered components.
    let user_count = world2
        .iter_entities()
        .filter(|e| {
            e.get::<TransformComponent>().is_some()
                || e.get::<VelocityComponent>().is_some()
                || e.get::<AccelerationComponent>().is_some()
                || e.get::<LifetimeComponent>().is_some()
                || e.get::<AabbComponent>().is_some()
                || e.get::<NameComponent>().is_some()
                || e.get::<CameraComponent>().is_some()
        })
        .count();
    assert_eq!(user_count, 0);
}

#[test]
fn v2_mesh_entries_are_dropped_on_load() {
    use gearx::engine::scene::{ComponentEntry, EntityData, LegacyMesh, Scene};

    let legacy = Scene {
        version: 2,
        name: "legacy3d".into(),
        entities: vec![EntityData {
            components: vec![
                ComponentEntry::Mesh(LegacyMesh {
                    vertices: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]],
                    indices: vec![0, 1],
                    vertex_buffer_handle: Some(7),
                    index_buffer_handle: None,
                }),
                ComponentEntry::Name(NameComponent("hero".into())),
            ],
        }],
    };
    let ron = ron::ser::to_string(&legacy).expect("encode legacy scene");

    let scene = load_from_string(&ron).expect("v2 scene with Mesh must still load");
    assert_eq!(scene.version, SCENE_FORMAT_VERSION);
    assert_eq!(scene.entities.len(), 1);
    assert_eq!(scene.entities[0].components.len(), 1);
    assert!(scene.entities[0]
        .components
        .iter()
        .all(|component| !matches!(component, ComponentEntry::Mesh(_))));
}

#[test]
fn unsupported_version_is_rejected() {
    let bogus = "(version: 999, name: \"future\", entities: [])";
    let err = load_from_string(bogus).expect_err("must reject v999");
    match err {
        SceneError::UnsupportedVersion { found, max } => {
            assert_eq!(found, 999);
            assert_eq!(max, SCENE_FORMAT_VERSION);
        }
        other => panic!("expected UnsupportedVersion, got {other:?}"),
    }
}

#[test]
fn save_load_via_file() {
    let (world, _) = make_populated_world();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("scene.ron");
    save(&world, "from_file", &path).unwrap();

    let scene = load(&path).unwrap();
    assert_eq!(scene.name, "from_file");
    assert_eq!(scene.entities.len(), 4);
}
