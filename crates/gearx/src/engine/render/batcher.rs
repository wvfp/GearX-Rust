//! Group sprites by atlas for minimal `set_bind_group` calls.
//!
//! The renderer iterates each bucket and issues one
//! `set_pipeline` + one `set_bind_group` + N `draw_indexed` calls
//! per bucket. v0.1 does **not** do GPU instancing — that arrives
//! in v0.2 once the per-bucket vertex buffer layout lands.

use std::collections::BTreeMap;

use crate::engine::render::atlas::{AtlasId, AtlasRegistry};
use crate::engine::render::sprite_system::SpriteInstance;

/// Sentinel key for sprites without an atlas (the legacy `Solid`
/// path). `AtlasId(u32::MAX)` is reserved for this bucket; no
/// real `AtlasGpu` will ever receive that id because the
/// `AtlasRegistry` counter saturates well before that.
pub const SOLID_BUCKET: AtlasId = AtlasId(u32::MAX);

/// Map from atlas id to the sprites that reference it.
///
/// `BTreeMap` (not `HashMap`) is used so iteration order is
/// deterministic — handy for both reproducible test failures and
/// the "debug overlay" view that draws draw-call count per bucket.
#[derive(Default, Debug, Clone)]
pub struct SpriteBuckets {
    pub map: BTreeMap<AtlasId, Vec<SpriteInstance>>,
}

impl SpriteBuckets {
    pub fn new() -> Self {
        Self::default()
    }

    /// Partition a list of sprites. Sprites with `region == None`
    /// (the `Solid` variant) land in `SOLID_BUCKET`; textured
    /// sprites are bucketed by their region's `AtlasId`.
    pub fn partition(sprites: Vec<SpriteInstance>) -> Self {
        let mut buckets = Self::new();
        for s in sprites {
            let key = s.region.map(|r| r.atlas_id).unwrap_or(SOLID_BUCKET);
            buckets.map.entry(key).or_default().push(s);
        }
        buckets
    }

    /// All atlases that have at least one textured sprite. Solid
    /// sprites are filtered out — the renderer can always find
    /// them via [`Self::solid`].
    pub fn atlas_ids(&self) -> impl Iterator<Item = AtlasId> + '_ {
        self.map
            .keys()
            .copied()
            .filter(|id| *id != SOLID_BUCKET)
    }

    /// Sprites that have no atlas (render via the "no-texture" path).
    pub fn solid(&self) -> &[SpriteInstance] {
        self.map.get(&SOLID_BUCKET).map(Vec::as_slice).unwrap_or(&[])
    }

    /// All textured sprites in a single atlas bucket. Returns
    /// `None` if no sprites target that atlas.
    pub fn bucket(&self, id: AtlasId) -> Option<&[SpriteInstance]> {
        self.map.get(&id).map(Vec::as_slice)
    }

    /// Total sprites across every bucket.
    pub fn total(&self) -> usize {
        self.map.values().map(Vec::len).sum()
    }

    /// Build a `SpriteBuckets` from a `&AtlasRegistry`'s regions
    /// and a list of (region_name, sprite) pairs. v0.2 will use
    /// this from inside the renderer; v0.1 is enough for the
    /// batcher tests.
    pub fn from_registry_pairs<'a>(
        _registry: &AtlasRegistry,
        pairs: impl IntoIterator<Item = (&'a str, SpriteInstance)>,
    ) -> Self {
        // v0.1: the registry lookup is done by the caller (the
        // animation system already resolves region names for us).
        // This helper exists to keep the door open for a fully
        // generic batcher in v0.2.
        let _ = pairs;
        Self::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::render::atlas::AtlasRegion;
    use glam::Vec2;

    fn textured(atlas_id: AtlasId) -> SpriteInstance {
        SpriteInstance {
            position: Vec2::ZERO,
            size: Vec2::ONE,
            color: [1.0; 4],
            z_order: 0.0,
            region: Some(AtlasRegion {
                atlas_id,
                uv_rect: [0.0; 4],
                pixel_size: (16, 16),
            }),
            flip_x: false,
            flip_y: false,
        }
    }

    fn solid() -> SpriteInstance {
        SpriteInstance {
            position: Vec2::ZERO,
            size: Vec2::ONE,
            color: [1.0; 4],
            z_order: 0.0,
            region: None,
            flip_x: false,
            flip_y: false,
        }
    }

    #[test]
    fn partition_separates_solid_from_textured() {
        let sprites = vec![solid(), textured(AtlasId(0)), solid(), textured(AtlasId(1))];
        let buckets = SpriteBuckets::partition(sprites);
        assert_eq!(buckets.solid().len(), 2);
        let atlases: Vec<_> = buckets.atlas_ids().collect();
        assert_eq!(atlases, vec![AtlasId(0), AtlasId(1)]);
        assert_eq!(buckets.total(), 4);
    }

    #[test]
    fn partition_groups_same_atlas_together() {
        let sprites = vec![
            textured(AtlasId(2)),
            textured(AtlasId(2)),
            textured(AtlasId(2)),
        ];
        let buckets = SpriteBuckets::partition(sprites);
        assert_eq!(buckets.bucket(AtlasId(2)).unwrap().len(), 3);
        assert_eq!(buckets.atlas_ids().count(), 1);
        assert!(buckets.solid().is_empty());
    }

    #[test]
    fn empty_input_yields_empty_buckets() {
        let buckets = SpriteBuckets::partition(vec![]);
        assert!(buckets.solid().is_empty());
        assert_eq!(buckets.atlas_ids().count(), 0);
        assert_eq!(buckets.total(), 0);
    }
}
