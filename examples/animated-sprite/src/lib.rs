//! Demo library — split out so the binary entry stays tiny and the
//! world-build logic is unit-testable.

use bevy_ecs::prelude::*;
use std::collections::HashMap;

use gearx::engine::ecs::components::SpriteComponent;
use gearx::engine::ecs::FrameTime;
use gearx::engine::render::animation::{
    animation_advance_system, AnimationClip, AnimationPlayer, LoopMode,
};
use gearx::engine::render::atlas::{AtlasGpu, AtlasId, AtlasRegion, AtlasRegistry};

/// Frame name list used by the walk clip.
pub const WALK_FRAMES: &[&str] = &["walk_0", "walk_1", "walk_2", "walk_3"];

/// FPS of the walk cycle.
pub const WALK_FPS: f32 = 8.0;

/// Build an `AtlasRegistry` with one atlas and four 32×32 walk
/// frames. The wgpu handles stay `None`; this demo only exercises
/// the CPU side of the renderer.
pub fn build_registry() -> AtlasRegistry {
    let mut regions = HashMap::new();
    for name in WALK_FRAMES {
        regions.insert((*name).to_string(), AtlasRegion::full(AtlasId(0), (32, 32)));
    }
    let mut registry = AtlasRegistry::default();
    registry.register(AtlasGpu {
        texture: None,
        view: None,
        sampler: None,
        regions,
    });
    registry
}

/// Build a fresh world with one walking entity.
pub fn spawn_world() -> World {
    let mut world = World::new();
    world.insert_resource(build_registry());
    world.insert_resource(FrameTime(0.0));

    let clip = AnimationClip::new(
        WALK_FRAMES.iter().map(|s| s.to_string()).collect(),
        WALK_FPS,
        LoopMode::Loop,
    );
    world.spawn((
        AnimationPlayer::new(clip),
        SpriteComponent::textured(
            glam::Vec2::ZERO,
            glam::Vec2::splat(1.0),
            AtlasRegion::full(AtlasId(0), (32, 32)),
        ),
    ));
    world
}

/// Tick the schedule by `dt` seconds and return the player's
/// current frame index.
pub fn tick(world: &mut World, dt: f32) -> usize {
    world.insert_resource(FrameTime(dt));
    let mut schedule = Schedule::default();
    schedule.add_systems(animation_advance_system);
    schedule.run(world);
    let mut q = world.query::<&AnimationPlayer>();
    q.iter(world).next().map(|p| p.current_frame).unwrap_or(0)
}

// ---------------------------------------------------------------------------
// Unit tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_has_one_atlas_with_four_frames() {
        let r = build_registry();
        assert_eq!(r.atlases.len(), 1);
        let atlas = r.get(AtlasId(0)).unwrap();
        assert_eq!(atlas.regions.len(), 4);
        for name in WALK_FRAMES {
            assert!(atlas.regions.contains_key(*name), "missing region {name}");
        }
    }

    #[test]
    fn walk_advances_through_frames() {
        let mut world = spawn_world();
        // 8 fps → 0.125s per frame.
        let f0 = tick(&mut world, 0.124);
        let f1 = tick(&mut world, 0.002);
        let f2 = tick(&mut world, 0.125);
        assert_eq!(f0, 0);
        assert_eq!(f1, 1);
        assert_eq!(f2, 2);
    }
}
