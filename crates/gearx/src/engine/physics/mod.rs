//! 2D physics integration (rapier2d-backed, feature `physics`).
//!
//! The *types* (RigidBody, Collider, PhysicsWorld) are always visible;
//! the *rapier API* is only available behind `cfg(feature = "physics")`.

mod components;
#[cfg(all(feature = "physics", feature = "agent-module"))]
mod module;
mod schedule;
mod systems;
mod world;

pub use components::{Collider, ColliderShape, RigidBody, RigidBodyKind};
#[cfg(all(feature = "physics", feature = "agent-module"))]
pub use module::PhysicsModule;
pub use schedule::physics_schedule;
pub use systems::{
    physics_fixed_step, physics_init_world, physics_step, physics_sync_ecs_to_rapier,
    physics_sync_rapier_to_ecs,
};
pub use world::{CollisionEvent, CollisionEvents, PhysicsHandle, PhysicsWorld, FIXED_DT};

// Re-export rapier's `PhysicsWorld` as the engine-level resource name.
// v0.1 keeps the simple `pub` fields rapier exposes; the engine resource
// is an alias for now, with the body_handle map etc. living alongside.
#[cfg(feature = "physics")]
pub use rapier2d::pipeline::PhysicsWorld as RapierPhysicsWorld;
