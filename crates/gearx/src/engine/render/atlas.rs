//! Texture atlas: one GPU texture holding many sub-rectangles, addressable
//! by name or by `AtlasRegion`. Used by `SpriteComponent::Textured`,
//! `AnimationClip`, and (in v0.2) `Tilemap` + `FontAtlas`.
//!
//! v0.1 keeps the GPU-side handles (`wgpu::Texture`, `TextureView`,
//! `Sampler`) as raw fields on `AtlasGpu`; tests construct dummy
//! values via `unsafe { std::mem::zeroed() }` because we never read
//! them on the CPU side. v0.2 will wrap them in `Arc` to drop the
//! `unsafe` requirement.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use serde::{Deserialize, Serialize};

/// Opaque identifier for a registered atlas. v0.1 uses simple `u32`
/// (no generational reuse). Two atlases always have distinct ids.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct AtlasId(pub u32);

/// Sub-rectangle of an atlas, in UV coordinates `[0, 1]`.
///
/// `(u_min, v_min, u_max, v_max)` is stored as a flat array for
/// `bytemuck` friendliness when the renderer lifts these into a
/// GPU-side uniform.
#[derive(Copy, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AtlasRegion {
    pub atlas_id: AtlasId,
    pub uv_rect: [f32; 4],
    pub pixel_size: (u32, u32),
}

impl AtlasRegion {
    /// A region that covers the entire atlas.
    pub fn full(atlas_id: AtlasId, pixel_size: (u32, u32)) -> Self {
        Self {
            atlas_id,
            uv_rect: [0.0, 0.0, 1.0, 1.0],
            pixel_size,
        }
    }

    /// Build a region with explicit UV bounds.
    pub fn new(atlas_id: AtlasId, uv_rect: [f32; 4], pixel_size: (u32, u32)) -> Self {
        Self {
            atlas_id,
            uv_rect,
            pixel_size,
        }
    }
}

/// `Default` exists so `#[derive(Reflect)]` on `SpriteComponent` can
/// reconstruct ignored fields; it is not a meaningful atlas region.
impl Default for AtlasRegion {
    fn default() -> Self {
        Self::full(AtlasId(0), (0, 0))
    }
}

/// Owned GPU data for a single atlas plus its named regions.
///
/// v0.1: the caller (an asset loader) constructs the `wgpu` side
/// from a packed image and a JSON / RON region manifest, then hands
/// the bundle to `AtlasRegistry::register`. v0.2 will swap the
/// `Option<wgpu::Texture>` for `Arc<wgpu::Texture>` so the registry
/// is `Send + Sync`.
///
/// The GPU fields are `Option<_>` (not raw `wgpu::Texture`) so test
/// code can register an atlas without spinning up a real GPU device
/// and without `unsafe { std::mem::zeroed() }`, which the `wgpu`
/// types disallow in wgpu ≥24 (the inner `NonNull` fields reject
/// zero).
pub struct AtlasGpu {
    pub texture: Option<wgpu::Texture>,
    pub view: Option<wgpu::TextureView>,
    pub sampler: Option<wgpu::Sampler>,
    /// Logical regions keyed by frame name (e.g. `"walk_0"`). The
    /// renderer uses these to look up the right `AtlasRegion` when
    /// an `AnimationPlayer` advances.
    pub regions: HashMap<String, AtlasRegion>,
}

/// Resource: every registered atlas in the running game.
///
/// `AtlasRegistry` is intentionally a plain `Resource` (not behind
/// a feature gate) — `SpriteComponent::Textured` references
/// `AtlasRegion` directly, so the type must always be visible.
#[derive(Resource, Default)]
pub struct AtlasRegistry {
    /// Live atlases, keyed by their assigned `AtlasId`.
    pub atlases: HashMap<AtlasId, AtlasGpu>,
    /// Monotonic id counter. Never reused (no generational
    /// recycling in v0.1) so older `AtlasRegion` values keep
    /// pointing at the same atlas for the entire session.
    pub next_id: u32,
}

impl AtlasRegistry {
    /// Register a new atlas and return its id.
    pub fn register(&mut self, gpu: AtlasGpu) -> AtlasId {
        let id = AtlasId(self.next_id);
        self.next_id = self
            .next_id
            .checked_add(1)
            .expect("AtlasRegistry: next_id overflow (u32)");
        self.atlases.insert(id, gpu);
        id
    }

    /// Look up an atlas by id.
    pub fn get(&self, id: AtlasId) -> Option<&AtlasGpu> {
        self.atlases.get(&id)
    }

    /// Look up a region by (atlas id, frame name).
    pub fn region(&self, atlas_id: AtlasId, name: &str) -> Option<AtlasRegion> {
        self.atlases
            .get(&atlas_id)
            .and_then(|a| a.regions.get(name).copied())
    }
}

// ---------------------------------------------------------------------------
// Unit tests (CPU only — no wgpu interaction).
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn dummy_atlas(regions: HashMap<String, AtlasRegion>) -> AtlasGpu {
        // v0.1: GPU fields stay `None`. The CPU side only reads
        // `regions`; v0.2 will plug in real `wgpu` handles from
        // an asset loader.
        AtlasGpu {
            texture: None,
            view: None,
            sampler: None,
            regions,
        }
    }

    #[test]
    fn full_region_is_unit_uv() {
        let r = AtlasRegion::full(AtlasId(7), (32, 64));
        assert_eq!(r.atlas_id, AtlasId(7));
        assert_eq!(r.uv_rect, [0.0, 0.0, 1.0, 1.0]);
        assert_eq!(r.pixel_size, (32, 64));
    }

    #[test]
    fn register_assigns_sequential_ids() {
        let mut r = AtlasRegistry::default();
        let a = r.register(dummy_atlas(HashMap::new()));
        let b = r.register(dummy_atlas(HashMap::new()));
        let c = r.register(dummy_atlas(HashMap::new()));
        assert_eq!(a, AtlasId(0));
        assert_eq!(b, AtlasId(1));
        assert_eq!(c, AtlasId(2));
        assert_eq!(r.atlases.len(), 3);
    }

    #[test]
    fn region_lookup_finds_named_frame() {
        let mut regions = HashMap::new();
        regions.insert("idle".into(), AtlasRegion::full(AtlasId(0), (16, 16)));
        let mut r = AtlasRegistry::default();
        let id = r.register(dummy_atlas(regions));
        assert!(r.region(id, "idle").is_some());
        assert!(r.region(id, "missing").is_none());
    }
}
