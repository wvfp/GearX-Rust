//! `PhysicsWorld` resource wrapping `rapier2d::pipeline::PhysicsWorld` + handle maps.

use std::collections::HashMap;

use bevy_ecs::prelude::*;

#[cfg(feature = "physics")]
use rapier2d::pipeline::PhysicsWorld as RapierWorld;

/// Default fixed timestep: 60 Hz. v0.1 hard-codes this; v0.2 will
/// expose it as a resource field for tunable simulation rates.
pub const FIXED_DT: f32 = 1.0 / 60.0;

/// Marker component carrying the rapier handle for an ECS entity that
/// has been synced into the physics world. Populated by
/// `physics_sync_ecs_to_rapier`; used by `physics_sync_rapier_to_ecs`
/// to push position updates back.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PhysicsHandle {
    /// Index into `PhysicsWorld::bodies`.
    pub body: u32,
    /// Generation of the body handle (rapier arena generation).
    pub generation: u32,
}

/// Top-level engine resource holding the rapier world + bookkeeping.
/// Always `Resource` (never `Option`) after `physics_init_world` has run.
#[derive(Resource)]
pub struct PhysicsWorld {
    /// The actual rapier world. Always populated when `PhysicsWorld` is
    /// constructed; left `None` only for type-system reasons when the
    /// `physics` feature is off.
    #[cfg(feature = "physics")]
    pub rapier: Option<RapierWorld>,

    /// `Entity → PhysicsHandle` for live bodies. Populated lazily by
    /// `physics_sync_ecs_to_rapier`; entries for despawned entities are
    /// pruned in the same pass.
    pub body_map: HashMap<Entity, PhysicsHandle>,

    /// Accumulator for fixed-step scheduling. Updated by
    /// `physics_step`; we step as many fixed-ticks as fit in the
    /// current frame's `FrameTime`.
    pub accumulator: f32,
}

impl PhysicsWorld {
    /// Construct a fresh physics world.
    #[cfg(feature = "physics")]
    pub fn new() -> Self {
        Self {
            rapier: Some(RapierWorld::new()),
            body_map: HashMap::new(),
            accumulator: 0.0,
        }
    }

    /// Stub for when the `physics` feature is off.
    #[cfg(not(feature = "physics"))]
    pub fn new() -> Self {
        Self {
            body_map: HashMap::new(),
            accumulator: 0.0,
        }
    }
}

impl Default for PhysicsWorld {
    fn default() -> Self {
        Self::new()
    }
}

/// One collision edge observed during the last step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CollisionEvent {
    pub entity_a: Entity,
    pub entity_b: Entity,
    /// `true` = contact started this step, `false` = contact ended.
    pub started: bool,
}

/// Buffer of `CollisionEvent`s for downstream systems to drain. Cleared
/// by `physics_step` after each rapier step.
#[derive(Resource, Default, Clone, Debug)]
pub struct CollisionEvents {
    pub events: Vec<CollisionEvent>,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `FIXED_DT` is the canonical 60 Hz step. v0.2 will make this
    /// tunable; v0.1 hard-codes it.
    #[test]
    fn fixed_dt_is_sixty_hz() {
        let expected = 1.0_f32 / 60.0_f32;
        assert!((FIXED_DT - expected).abs() < 1e-6);
    }

    /// A fresh `PhysicsWorld` must have an empty `body_map` and a
    /// zeroed accumulator. (When the `physics` feature is on, the
    /// `rapier` field is also populated; we only assert the
    /// feature-agnostic fields here.)
    #[test]
    fn new_world_starts_empty() {
        let w = PhysicsWorld::new();
        assert!(w.body_map.is_empty());
        assert_eq!(w.accumulator, 0.0);
    }

    /// `Default` impl must agree with `new()`.
    #[test]
    fn default_matches_new() {
        let a = PhysicsWorld::default();
        let b = PhysicsWorld::new();
        assert_eq!(a.body_map.len(), b.body_map.len());
        assert_eq!(a.accumulator, b.accumulator);
    }

    /// `CollisionEvents::default()` must give an empty buffer.
    #[test]
    fn collision_events_default_is_empty() {
        let e = CollisionEvents::default();
        assert!(e.events.is_empty());
    }
}
