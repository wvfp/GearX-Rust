//! RigidBody + Collider components and shape descriptors.

use bevy_ecs::prelude::*;
use serde::{Deserialize, Serialize};

/// Marker + kind for a physics body. The actual rapier handle is
/// stored in `PhysicsWorld::body_map`, keyed by `Entity`.
#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RigidBody {
    pub kind: RigidBodyKind,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RigidBodyKind {
    /// Affected by gravity and forces; position updated by step.
    Dynamic,
    /// Immovable (e.g. walls, floors).
    Fixed,
}

/// Shape + material description. v0.1 only supports ball and cuboid;
/// polygon / capsule / heightfield land in v0.2.
#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Collider {
    pub shape: ColliderShape,
    /// kg / m² — used for mass derivation by rapier.
    pub density: f32,
    /// Bounciness: 0 = no bounce, 1 = perfectly elastic.
    pub restitution: f32,
}

impl Default for Collider {
    fn default() -> Self {
        Self {
            shape: ColliderShape::Ball { radius: 0.5 },
            density: 1.0,
            restitution: 0.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ColliderShape {
    Ball { radius: f32 },
    Cuboid { hx: f32, hy: f32 },
}

impl ColliderShape {
    /// Convert to rapier's shape builder. Lives in a `pub(crate)` method
    /// because rapier import is feature-gated. Used by tests / future
    /// direct-rapier code; the v0.1 systems build the rapier collider
    /// inline to keep the call site readable.
    #[cfg(feature = "physics")]
    #[allow(dead_code)]
    pub(crate) fn to_rapier(&self) -> rapier2d::geometry::ColliderBuilder {
        match *self {
            ColliderShape::Ball { radius } => {
                rapier2d::geometry::ColliderBuilder::ball(radius)
            }
            ColliderShape::Cuboid { hx, hy } => {
                rapier2d::geometry::ColliderBuilder::cuboid(hx, hy)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Default `Collider` should be a unit-density ball with no bounce.
    /// This is the shape used by `physics_sync_ecs_to_rapier` when an
    /// entity has no `Collider` component.
    #[test]
    fn collider_default_is_ball_unit_density_no_bounce() {
        let c = Collider::default();
        assert_eq!(c.density, 1.0);
        assert_eq!(c.restitution, 0.0);
        match c.shape {
            ColliderShape::Ball { radius } => assert!((radius - 0.5).abs() < 1e-6),
            _ => panic!("default must be a Ball"),
        }
    }

    /// `ColliderShape` must round-trip through serde — Scene save/load
    /// uses serde to persist entity components, and the physics shape
    /// is part of the entity's serializable state.
    #[test]
    fn collider_shape_round_trips_serde() {
        let ball = ColliderShape::Ball { radius: 1.25 };
        let json = serde_json::to_string(&ball).unwrap();
        let back: ColliderShape = serde_json::from_str(&json).unwrap();
        assert_eq!(back, ball);

        let cuboid = ColliderShape::Cuboid { hx: 1.0, hy: 2.0 };
        let json = serde_json::to_string(&cuboid).unwrap();
        let back: ColliderShape = serde_json::from_str(&json).unwrap();
        assert_eq!(back, cuboid);
    }

    /// `RigidBodyKind` partial-equality holds for both variants.
    #[test]
    fn rigid_body_kind_partial_eq() {
        assert_eq!(RigidBodyKind::Dynamic, RigidBodyKind::Dynamic);
        assert_eq!(RigidBodyKind::Fixed, RigidBodyKind::Fixed);
        assert_ne!(RigidBodyKind::Dynamic, RigidBodyKind::Fixed);
    }
}
