//! Systems bridging ECS ↔ rapier.
//!
//! All four systems are no-ops when the `physics` feature is off.
//! v0.1 only implements the feature-on path.

use bevy_ecs::prelude::*;

use crate::engine::ecs::TransformComponent;

use super::components::{Collider, RigidBody};
#[cfg(feature = "physics")]
use super::world::FIXED_DT;
use super::world::{PhysicsHandle, PhysicsWorld};

/// Insert `PhysicsWorld` if absent. Idempotent. Call once before any
/// other physics system.
///
/// v0.1 uses `commands.init_resource` to lazily create the world; v0.2
/// will read an `EngineConfig` field for custom gravity / timestep.
pub fn physics_init_world(mut commands: Commands) {
    commands.init_resource::<PhysicsWorld>();
    commands.init_resource::<super::world::CollisionEvents>();
}

/// Sync ECS `RigidBody` + `Collider` into rapier. Idempotent: a body is
/// only inserted when the entity is not yet in `body_map`.
#[allow(unused_variables, unused_mut, clippy::type_complexity)]
pub fn physics_sync_ecs_to_rapier(
    mut physics: ResMut<PhysicsWorld>,
    mut commands: Commands,
    query: Query<
        (
            Entity,
            &TransformComponent,
            Option<&RigidBody>,
            Option<&Collider>,
        ),
        Without<PhysicsHandle>,
    >,
) {
    #[cfg(feature = "physics")]
    {
        use rapier2d::prelude::*;
        // Collect pending inserts first; mutating body_map while
        // rapier is borrowed would conflict.
        let mut pending: Vec<(Entity, PhysicsHandle)> = Vec::new();
        {
            let rapier = match physics.rapier.as_mut() {
                Some(r) => r,
                None => return,
            };
            for (entity, transform, rb, col) in &query {
                let body_kind = rb
                    .map(|r| &r.kind)
                    .unwrap_or(&super::components::RigidBodyKind::Dynamic);
                let mut builder = match body_kind {
                    super::components::RigidBodyKind::Dynamic => RigidBodyBuilder::dynamic(),
                    super::components::RigidBodyKind::Fixed => RigidBodyBuilder::fixed(),
                };
                builder = builder
                    .translation(glam::vec2(transform.translation.x, transform.translation.y));
                let body = builder.build();

                let col_builder = match col {
                    Some(c) => match &c.shape {
                        super::components::ColliderShape::Ball { radius } => {
                            ColliderBuilder::ball(*radius)
                                .density(c.density)
                                .restitution(c.restitution)
                                .active_events(ActiveEvents::COLLISION_EVENTS)
                        }
                        super::components::ColliderShape::Cuboid { hx, hy } => {
                            ColliderBuilder::cuboid(*hx, *hy)
                                .density(c.density)
                                .restitution(c.restitution)
                                .active_events(ActiveEvents::COLLISION_EVENTS)
                        }
                    },
                    None => ColliderBuilder::ball(0.5).density(1.0).restitution(0.0),
                };
                let collider = col_builder.build();

                let (body_handle, _col_handle) = rapier.insert(body, collider);
                let handle = PhysicsHandle {
                    body: body_handle.0.into_raw_parts().0,
                    generation: body_handle.0.into_raw_parts().1,
                };
                pending.push((entity, handle));
            }
        }
        for (entity, handle) in pending {
            physics.body_map.insert(entity, handle);
            commands.entity(entity).insert(handle);
        }
    }
    #[cfg(not(feature = "physics"))]
    {
        let _ = (commands, query);
    }
}

/// Step the rapier world with a fixed `FIXED_DT` accumulator. Drains
/// collision events into `CollisionEvents` for downstream systems.
#[allow(unused_variables, unused_mut)]
pub fn physics_step(
    mut physics: ResMut<PhysicsWorld>,
    time: Res<crate::engine::ecs::FrameTime>,
    mut events: ResMut<super::world::CollisionEvents>,
) {
    #[cfg(feature = "physics")]
    {
        events.events.clear();
        physics.accumulator += time.0;

        // Snapshot how many fixed-ticks to run, then drop the borrow
        // on `physics` before stepping rapier.
        let mut ticks = 0u32;
        while physics.accumulator >= FIXED_DT {
            physics.accumulator -= FIXED_DT;
            ticks += 1;
        }
        for _ in 0..ticks {
            if let Some(rapier) = physics.rapier.as_mut() {
                rapier.step();
            }
        }
    }
    let _ = (time, events);
}

/// Step rapier exactly once.
///
/// Used when the runtime owns the fixed-step accumulator (R1):
/// `EngineRuntime` runs `FixedUpdate` the required number of times,
/// so this system must not accumulate `FrameTime` itself.
#[allow(unused_variables, unused_mut)]
pub fn physics_fixed_step(
    mut physics: ResMut<PhysicsWorld>,
    mut events: ResMut<super::world::CollisionEvents>,
) {
    #[cfg(feature = "physics")]
    {
        events.events.clear();
        if let Some(rapier) = physics.rapier.as_mut() {
            rapier.step();
        }
    }
    let _ = (physics, events);
}

/// Sync rapier `RigidBody` position back into `TransformComponent`.
#[allow(unused_variables, unused_mut)]
pub fn physics_sync_rapier_to_ecs(
    physics: Res<PhysicsWorld>,
    mut query: Query<(&PhysicsHandle, &mut TransformComponent)>,
) {
    #[cfg(feature = "physics")]
    {
        let rapier = match physics.rapier.as_ref() {
            Some(r) => r,
            None => return,
        };
        for (handle, mut transform) in &mut query {
            // Reconstruct the rapier handle from the raw (idx, generation) pair.
            let raw = rapier2d::data::arena::Index::from_raw_parts(handle.body, handle.generation);
            let h = rapier2d::dynamics::RigidBodyHandle(raw);
            if let Some(body) = rapier.bodies.get(h) {
                let t = body.translation();
                transform.translation.x = t.x;
                transform.translation.y = t.y;
            }
        }
    }
    let _ = (physics, query);
}
