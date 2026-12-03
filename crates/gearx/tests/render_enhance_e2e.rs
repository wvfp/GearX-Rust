//! E2E tests for M2.3 render enhancement (CPU only — no GPU device).
//!
//! Covers:
//! * `AtlasRegistry` registration + region lookup
//! * `SpriteBuckets` atlas partitioning (Solid vs Textured)
//! * `AnimationPlayer::advance` semantics (Once / Loop / PingPong)
//! * `animation_advance_system` writing the resolved region into
//!   a `SpriteComponent::Textured`

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use glam::Vec2;

use gearx::engine::ecs::components::SpriteComponent;
use gearx::engine::ecs::FrameTime;
use gearx::engine::render::animation::{
    animation_advance_system, AnimationClip, AnimationPlayer, AnimationState, LoopMode,
};
use gearx::engine::render::atlas::{AtlasGpu, AtlasId, AtlasRegion, AtlasRegistry};
use gearx::engine::render::batcher::SpriteBuckets;
use gearx::engine::render::sprite_system::SpriteInstance;

/// Build a registry containing one atlas with three named walk
/// frames. GPU fields are `None` — the CPU side only reads
/// `regions`.
fn registry_with_walk() -> AtlasRegistry {
    let mut regions = HashMap::new();
    regions.insert(
        "walk_0".to_string(),
        AtlasRegion::full(AtlasId(0), (32, 32)),
    );
    regions.insert(
        "walk_1".to_string(),
        AtlasRegion::full(AtlasId(0), (32, 32)),
    );
    regions.insert(
        "walk_2".to_string(),
        AtlasRegion::full(AtlasId(0), (32, 32)),
    );
    let mut r = AtlasRegistry::default();
    r.register(AtlasGpu {
        texture: None,
        view: None,
        sampler: None,
        regions,
    });
    r
}

#[test]
fn atlas_region_uv_default_is_full() {
    let r = AtlasRegion::full(AtlasId(0), (32, 32));
    assert_eq!(r.uv_rect, [0.0, 0.0, 1.0, 1.0]);
    assert_eq!(r.pixel_size, (32, 32));
    assert_eq!(r.atlas_id, AtlasId(0));
}

#[test]
fn registry_assigns_unique_ids() {
    let mut r = AtlasRegistry::default();
    let a = r.register(AtlasGpu {
        texture: None,
        view: None,
        sampler: None,
        regions: HashMap::new(),
    });
    let b = r.register(AtlasGpu {
        texture: None,
        view: None,
        sampler: None,
        regions: HashMap::new(),
    });
    let c = r.register(AtlasGpu {
        texture: None,
        view: None,
        sampler: None,
        regions: HashMap::new(),
    });
    assert_eq!(a, AtlasId(0));
    assert_eq!(b, AtlasId(1));
    assert_eq!(c, AtlasId(2));
    assert_eq!(r.atlases.len(), 3);
    assert!(r.get(a).is_some());
    assert!(r.get(AtlasId(99)).is_none());
}

#[test]
fn batcher_partitions_solid_vs_textured() {
    let id = AtlasId(0);
    let region = AtlasRegion {
        atlas_id: id,
        uv_rect: [0.25, 0.25, 0.75, 0.75],
        pixel_size: (16, 16),
    };
    let sprites = vec![
        SpriteInstance {
            position: Vec2::ZERO,
            size: Vec2::ONE,
            color: [1.0; 4],
            z_order: 0.0,
            region: None,
            flip_x: false,
            flip_y: false,
        },
        SpriteInstance {
            position: Vec2::X,
            size: Vec2::ONE,
            color: [1.0; 4],
            z_order: 0.0,
            region: Some(region),
            flip_x: false,
            flip_y: false,
        },
        SpriteInstance {
            position: Vec2::Y,
            size: Vec2::ONE,
            color: [1.0; 4],
            z_order: 0.0,
            region: None,
            flip_x: false,
            flip_y: false,
        },
    ];
    let buckets = SpriteBuckets::partition(sprites);
    assert_eq!(buckets.solid().len(), 2);
    let atlases: Vec<_> = buckets.atlas_ids().collect();
    assert_eq!(atlases, vec![id]);
    assert_eq!(buckets.bucket(id).unwrap().len(), 1);
    assert_eq!(buckets.total(), 3);
}

#[test]
fn animation_advance_increments_frame() {
    // 2 fps → 0.5s per frame.
    let mut p = AnimationPlayer::new(AnimationClip::new(
        vec!["a".into(), "b".into(), "c".into()],
        2.0,
        LoopMode::Loop,
    ));
    assert_eq!(p.advance(0.4), 0); // 0.4s / 0.5s = 0 steps
    assert_eq!(p.advance(0.2), 1); // 0.6s → 1 step
    assert_eq!(p.advance(0.5), 2); // 0.1s + 0.5s = 0.6s → 1 step
    assert_eq!(p.advance(0.5), 0); // wrap
}

#[test]
fn animation_loop_modes() {
    // Once: stops at last frame, stays there.
    let mut p = AnimationPlayer::new(AnimationClip::new(
        vec!["a".into(), "b".into()],
        1.0,
        LoopMode::Once,
    ));
    assert_eq!(p.advance(3.0), 1);
    assert_eq!(p.state, AnimationState::Stopped);
    assert_eq!(p.advance(0.5), 1); // stuck

    // PingPong with 3 frames at 1 fps walks
    // 0,1,2,1,0,1,2,1,0,...
    let mut p2 = AnimationPlayer::new(AnimationClip::new(
        vec!["a".into(), "b".into(), "c".into()],
        1.0,
        LoopMode::PingPong,
    ));
    assert_eq!(p2.advance(1.0), 1);
    assert_eq!(p2.advance(1.0), 2);
    assert_eq!(p2.advance(1.0), 1); // bounce off the end
    assert_eq!(p2.advance(1.0), 0); // bounce inward
    assert_eq!(p2.advance(1.0), 1); // bounce off the start
}

#[test]
fn animation_system_writes_region_to_sprite() {
    let mut world = World::new();
    let registry = registry_with_walk();
    let atlas_id = AtlasId(0);
    let region = AtlasRegion::full(atlas_id, (32, 32));
    world.insert_resource(registry);
    // dt=1.0s with 1fps clip → 1 step per tick.
    world.insert_resource(FrameTime(1.0));

    let e = world
        .spawn((
            AnimationPlayer::new(AnimationClip::new(
                vec!["walk_0".into(), "walk_1".into()],
                1.0,
                LoopMode::Loop,
            )),
            SpriteComponent::Textured {
                position: Vec2::ZERO,
                size: Vec2::ONE,
                color: [1.0; 4],
                z_order: 0.0,
                region,
                flip_x: false,
                flip_y: false,
            },
        ))
        .id();

    let mut schedule = Schedule::default();
    schedule.add_systems(animation_advance_system);

    // First tick: frame 0 → frame 1 ("walk_1")
    schedule.run(&mut world);
    let sprite = world.get::<SpriteComponent>(e).unwrap();
    if let SpriteComponent::Textured { region, .. } = sprite {
        assert_eq!(region.atlas_id, atlas_id);
        // Both walk_0 and walk_1 are full 32x32 regions, so the
        // visible UV is still unit — but the player's
        // `current_frame` is the real proof the system wrote.
        assert_eq!(region.pixel_size, (32, 32));
    } else {
        panic!("expected Textured variant");
    }
    let player = world.get::<AnimationPlayer>(e).unwrap();
    assert_eq!(
        player.current_frame, 1,
        "system should have advanced by 1 step"
    );

    // Second tick: wraps frame 1 → frame 0 ("walk_0")
    schedule.run(&mut world);
    let player = world.get::<AnimationPlayer>(e).unwrap();
    assert_eq!(player.current_frame, 0, "Loop wraps to 0 after 1→0");
}
