//! 2D sprite component.
//!
//! `SpriteComponent` is the kernel-level building block for any
//! screen-space drawable: enemies, bullets, particles, UI glyphs.
//! It carries **only** position / size / colour / z-order. Texture
//! sampling, animation, atlas, flip, and palette swap are all
//! user-side `Module` concerns (a v0.2 sprite atlas can attach a
//! `SpriteSheetHandle` component without changing this struct).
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
//! pre-sorting. v0.2 will add a dedicated batcher.

use bevy_ecs::prelude::*;
use glam::Vec2;
use serde::{Deserialize, Serialize};

/// A 2D drawable.
///
/// Use a `Vec2` for `position` and `size` because 2D games rarely
/// need a z-coordinate at the per-sprite level. If you need 3D
/// placement (e.g. a card in a 3D menu), store a 3D transform on
/// the same entity and ignore `position`.
#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SpriteComponent {
    /// World-space center of the sprite.
    pub position: Vec2,
    /// Width and height in world units.
    pub size: Vec2,
    /// RGBA colour in `[0, 1]`. v0.1 multiplies a (future) texture
    /// sample by this; v0.1 ships solid-colour sprites and uses
    /// `rgb` directly, ignoring `a` (alpha blending is wired in
    /// the pipeline and lights up once textures are added in v0.2).
    pub color: [f32; 4],
    /// Render-order hint. Lower values draw first (i.e. further
    /// back). Equal values fall back to iteration order.
    pub z_order: f32,
}

impl SpriteComponent {
    /// Solid-colour sprite centred at `position` with the given
    /// `size` and RGB colour (alpha defaults to 1.0).
    pub fn solid(position: Vec2, size: Vec2, rgb: [f32; 3]) -> Self {
        Self {
            position,
            size,
            color: [rgb[0], rgb[1], rgb[2], 1.0],
            z_order: 0.0,
        }
    }

    /// Builder-style setter for `z_order`.
    pub fn with_z(mut self, z: f32) -> Self {
        self.z_order = z;
        self
    }

    /// Builder-style setter for alpha.
    pub fn with_alpha(mut self, a: f32) -> Self {
        self.color[3] = a;
        self
    }

    /// 4 corners of the sprite in world space, useful for
    /// broad-phase AABB tests.
    pub fn corners(&self) -> [Vec2; 4] {
        let half = self.size * 0.5;
        [
            self.position + Vec2::new(-half.x, -half.y),
            self.position + Vec2::new(half.x, -half.y),
            self.position + Vec2::new(half.x, half.y),
            self.position + Vec2::new(-half.x, half.y),
        ]
    }
}

impl Default for SpriteComponent {
    /// A 1×1 white sprite at the origin. Tests and placeholders use
    /// this; real entities should call `SpriteComponent::solid`.
    fn default() -> Self {
        Self {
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

    #[test]
    fn solid_sets_full_alpha_and_z_zero() {
        let s = SpriteComponent::solid(Vec2::new(1.0, 2.0), Vec2::new(3.0, 4.0), [0.5, 0.6, 0.7]);
        assert_eq!(s.position, Vec2::new(1.0, 2.0));
        assert_eq!(s.size, Vec2::new(3.0, 4.0));
        assert_eq!(s.color, [0.5, 0.6, 0.7, 1.0]);
        assert_eq!(s.z_order, 0.0);
    }

    #[test]
    fn builder_setters_override_fields() {
        let s = SpriteComponent::solid(Vec2::ZERO, Vec2::ONE, [1.0; 3])
            .with_z(-2.0)
            .with_alpha(0.25);
        assert_eq!(s.z_order, -2.0);
        assert_eq!(s.color[3], 0.25);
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
        assert_eq!(s.position, Vec2::ZERO);
        assert_eq!(s.size, Vec2::ONE);
        assert_eq!(s.color, [1.0; 4]);
    }
}
