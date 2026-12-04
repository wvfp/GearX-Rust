//! 2D sprite components.
//!
//! Two variants:
//! * `Solid` — single colour, no texture. v0.1 fallback.
//! * `Textured` — references an `AtlasRegion` from `AtlasRegistry`,
//!   with optional `flip_x` / `flip_y`.
//!
//! ## Coordinate system
//!
//! Position is `Vec2` in **world space**. The orthographic camera
//! (see `engine::camera::OrthographicCamera`) maps world space to
//! clip space. y-axis points **up** by convention; the engine does
//! not flip the viewport for you.
//!
//! ## Render order
//!
//! `z_order` is a hint to the renderer; lower values draw first.
//! v0.1 draws sprites in iteration order, so back-to-front layering
//! relies on `z_order` being a small `f32` and the system
//! pre-sorting. v0.2 will route through `SpriteBuckets`.

use bevy_ecs::prelude::*;
use glam::Vec2;
use serde::{Deserialize, Serialize};

use crate::engine::render::atlas::AtlasRegion;

/// A 2D drawable.
///
/// Use a `Vec2` for `position` and `size` because 2D games rarely
/// need a z-coordinate at the per-sprite level. If you need 3D
/// placement (e.g. a card in a 3D menu), store a 3D transform on
/// the same entity and ignore `position`.
#[cfg_attr(feature = "editor", derive(bevy_reflect::Reflect))]
#[cfg_attr(feature = "editor", reflect(from_reflect = false))]
#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum SpriteComponent {
    /// Solid-colour quad. v0.1 ships only this path; no texture
    /// sampling is performed for it.
    Solid {
        #[cfg_attr(feature = "editor", reflect(ignore))]
        position: Vec2,
        #[cfg_attr(feature = "editor", reflect(ignore))]
        size: Vec2,
        color: [f32; 4],
        z_order: f32,
    },
    /// Textured quad that samples a sub-region of a registered
    /// `AtlasGpu`. `flip_x` / `flip_y` mirror the UVs at sample
    /// time without mutating the underlying `AtlasRegion`.
    Textured {
        #[cfg_attr(feature = "editor", reflect(ignore))]
        position: Vec2,
        #[cfg_attr(feature = "editor", reflect(ignore))]
        size: Vec2,
        color: [f32; 4],
        z_order: f32,
        #[cfg_attr(feature = "editor", reflect(ignore))]
        region: AtlasRegion,
        flip_x: bool,
        flip_y: bool,
    },
}

impl SpriteComponent {
    /// Solid-colour sprite centred at `position` with the given
    /// `size` and RGB colour (alpha defaults to 1.0).
    pub fn solid(position: Vec2, size: Vec2, rgb: [f32; 3]) -> Self {
        Self::Solid {
            position,
            size,
            color: [rgb[0], rgb[1], rgb[2], 1.0],
            z_order: 0.0,
        }
    }

    /// Textured sprite covering the entire `region` (use
    /// `AtlasRegion::full` for an unsliced atlas).
    pub fn textured(position: Vec2, size: Vec2, region: AtlasRegion) -> Self {
        Self::Textured {
            position,
            size,
            color: [1.0; 4],
            z_order: 0.0,
            region,
            flip_x: false,
            flip_y: false,
        }
    }

    /// Builder-style setter for `z_order`. Works on either variant.
    pub fn with_z(mut self, z: f32) -> Self {
        match &mut self {
            Self::Solid { z_order, .. } | Self::Textured { z_order, .. } => *z_order = z,
        }
        self
    }

    /// Builder-style setter for alpha. Works on either variant.
    pub fn with_alpha(mut self, a: f32) -> Self {
        match &mut self {
            Self::Solid { color, .. } | Self::Textured { color, .. } => color[3] = a,
        }
        self
    }

    /// Current z-order hint.
    pub fn z_order(&self) -> f32 {
        match self {
            Self::Solid { z_order, .. } | Self::Textured { z_order, .. } => *z_order,
        }
    }

    /// Current world-space position.
    pub fn position(&self) -> Vec2 {
        match self {
            Self::Solid { position, .. } | Self::Textured { position, .. } => *position,
        }
    }

    /// Current world-space size.
    pub fn size(&self) -> Vec2 {
        match self {
            Self::Solid { size, .. } | Self::Textured { size, .. } => *size,
        }
    }

    /// Update the world-space position. Used by the demo and the
    /// physics bridge; keeps callers from pattern-matching the
    /// variant themselves.
    pub fn set_position(&mut self, pos: Vec2) {
        match self {
            Self::Solid { position, .. } | Self::Textured { position, .. } => *position = pos,
        }
    }

    /// 4 corners of the sprite in world space, useful for
    /// broad-phase AABB tests. Works on either variant.
    pub fn corners(&self) -> [Vec2; 4] {
        let pos = self.position();
        let size = self.size();
        let half = size * 0.5;
        [
            pos + Vec2::new(-half.x, -half.y),
            pos + Vec2::new(half.x, -half.y),
            pos + Vec2::new(half.x, half.y),
            pos + Vec2::new(-half.x, half.y),
        ]
    }
}

impl Default for SpriteComponent {
    /// A 1×1 white solid sprite at the origin. Tests and
    /// placeholders use this; real entities should call
    /// `SpriteComponent::solid` or `SpriteComponent::textured`.
    fn default() -> Self {
        Self::Solid {
            position: Vec2::ZERO,
            size: Vec2::ONE,
            color: [1.0; 4],
            z_order: 0.0,
        }
    }
}

// ---------------------------------------------------------------------------
// Unit tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::render::atlas::AtlasId;

    #[test]
    fn solid_sets_full_alpha_and_z_zero() {
        let s = SpriteComponent::solid(Vec2::new(1.0, 2.0), Vec2::new(3.0, 4.0), [0.5, 0.6, 0.7]);
        match &s {
            SpriteComponent::Solid { color, z_order, .. } => {
                assert_eq!(*color, [0.5, 0.6, 0.7, 1.0]);
                assert_eq!(*z_order, 0.0);
            }
            _ => panic!("expected Solid"),
        }
    }

    #[test]
    fn builder_setters_override_fields() {
        let s = SpriteComponent::solid(Vec2::ZERO, Vec2::ONE, [1.0; 3])
            .with_z(-2.0)
            .with_alpha(0.25);
        assert_eq!(s.z_order(), -2.0);
        match &s {
            SpriteComponent::Solid { color, .. } => assert_eq!(color[3], 0.25),
            _ => panic!("expected Solid"),
        }
    }

    #[test]
    fn corners_return_axis_aligned_quad() {
        let s = SpriteComponent::solid(Vec2::new(10.0, 20.0), Vec2::new(4.0, 6.0), [1.0; 3]);
        let [bl, br, tr, tl] = s.corners();
        assert_eq!(bl, Vec2::new(8.0, 17.0));
        assert_eq!(br, Vec2::new(12.0, 17.0));
        assert_eq!(tr, Vec2::new(12.0, 23.0));
        assert_eq!(tl, Vec2::new(8.0, 23.0));
    }

    #[test]
    fn default_is_1x1_white_at_origin() {
        let s = SpriteComponent::default();
        assert_eq!(s.position(), Vec2::ZERO);
        assert_eq!(s.size(), Vec2::ONE);
    }

    #[test]
    fn textured_constructor_wraps_region() {
        let region = AtlasRegion::full(AtlasId(3), (32, 32));
        let s = SpriteComponent::textured(Vec2::new(1.0, 2.0), Vec2::splat(0.5), region);
        match s {
            SpriteComponent::Textured {
                position,
                size,
                region: r,
                flip_x,
                flip_y,
                ..
            } => {
                assert_eq!(position, Vec2::new(1.0, 2.0));
                assert_eq!(size, Vec2::splat(0.5));
                assert_eq!(r.atlas_id, AtlasId(3));
                assert!(!flip_x);
                assert!(!flip_y);
            }
            _ => panic!("expected Textured"),
        }
    }

    #[test]
    fn set_position_works_on_both_variants() {
        let mut solid = SpriteComponent::solid(Vec2::ZERO, Vec2::ONE, [1.0; 3]);
        solid.set_position(Vec2::new(5.0, 6.0));
        assert_eq!(solid.position(), Vec2::new(5.0, 6.0));

        let mut tex = SpriteComponent::textured(
            Vec2::ZERO,
            Vec2::ONE,
            AtlasRegion::full(AtlasId(0), (16, 16)),
        );
        tex.set_position(Vec2::new(-1.0, 2.0));
        assert_eq!(tex.position(), Vec2::new(-1.0, 2.0));
    }
}
