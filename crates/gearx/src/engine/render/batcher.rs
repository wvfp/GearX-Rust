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
        self.map.keys().copied().filter(|id| *id != SOLID_BUCKET)
    }

    /// Sprites that have no atlas (render via the "no-texture" path).
    pub fn solid(&self) -> &[SpriteInstance] {
        self.map
            .get(&SOLID_BUCKET)
            .map(Vec::as_slice)
            .unwrap_or(&[])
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

/// GPU-ready instance emitted by the 2D pipeline. One instance = one
/// textured quad. `uv_rect` is `[u_min, v_min, u_max, v_max]`;
/// solid sprites use the pipeline's 1×1 white texture with full UVs.
#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct GpuSpriteInstance {
    pub model: [[f32; 4]; 4],
    pub uv_rect: [f32; 4],
    pub color: [f32; 4],
    /// `1.0` = normal, `-1.0` = mirrored.
    pub flip: [f32; 2],
    pub _pad: [f32; 2],
}

impl GpuSpriteInstance {
    pub fn from_cpu(s: &SpriteInstance) -> Self {
        let model = glam::Mat4::from_scale_rotation_translation(
            glam::Vec3::new(s.size.x, s.size.y, 1.0),
            glam::Quat::IDENTITY,
            glam::Vec3::new(s.position.x, s.position.y, s.z_order),
        );
        let uv_rect = s.region.map(|r| r.uv_rect).unwrap_or([0.0, 0.0, 1.0, 1.0]);
        Self {
            model: model.to_cols_array_2d(),
            uv_rect,
            color: s.color,
            flip: [
                if s.flip_x { -1.0 } else { 1.0 },
                if s.flip_y { -1.0 } else { 1.0 },
            ],
            _pad: [0.0; 2],
        }
    }
}

/// One draw call: every instance in a batch shares the same atlas
/// texture (or `None` for the white fallback).
#[derive(Debug, Clone)]
pub struct SpriteBatch {
    pub atlas_id: Option<AtlasId>,
    pub instances: Vec<GpuSpriteInstance>,
}

/// Bucket CPU sprites by atlas, preserving per-bucket z order.
///
/// Batches are emitted in ascending atlas id (solid first) so the
/// draw sequence is deterministic. Within a bucket instances stay
/// sorted by `z_order` (the input is already sorted by
/// [`collect_sprites`](crate::engine::render::collect_sprites)).
pub fn build_batches(sprites: &[SpriteInstance]) -> Vec<SpriteBatch> {
    let mut buckets: BTreeMap<Option<AtlasId>, Vec<GpuSpriteInstance>> = BTreeMap::new();
    for s in sprites {
        let key = s.region.map(|r| r.atlas_id);
        buckets
            .entry(key)
            .or_default()
            .push(GpuSpriteInstance::from_cpu(s));
    }
    buckets
        .into_iter()
        .map(|(atlas_id, instances)| SpriteBatch {
            atlas_id,
            instances,
        })
        .collect()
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

    #[test]
    fn build_batches_groups_by_atlas() {
        let sprites = vec![
            textured(AtlasId(1)),
            solid(),
            textured(AtlasId(1)),
            textured(AtlasId(2)),
        ];
        let batches = build_batches(&sprites);
        assert_eq!(batches.len(), 3);
        assert_eq!(batches[0].atlas_id, None);
        assert_eq!(batches[0].instances.len(), 1);
        assert_eq!(batches[1].atlas_id, Some(AtlasId(1)));
        assert_eq!(batches[1].instances.len(), 2);
        assert_eq!(batches[2].atlas_id, Some(AtlasId(2)));
    }

    #[test]
    fn gpu_instance_encodes_uv_color_and_flip() {
        let mut s = textured(AtlasId(0));
        s.flip_x = true;
        s.color = [0.1, 0.2, 0.3, 0.4];
        if let Some(r) = s.region.as_mut() {
            r.uv_rect = [0.25, 0.5, 0.75, 1.0];
        }
        let gpu = GpuSpriteInstance::from_cpu(&s);
        assert_eq!(gpu.uv_rect, [0.25, 0.5, 0.75, 1.0]);
        assert_eq!(gpu.color, [0.1, 0.2, 0.3, 0.4]);
        assert_eq!(gpu.flip, [-1.0, 1.0]);
        // Translation column of the model matrix.
        assert_eq!([gpu.model[3][0], gpu.model[3][1]], [0.0, 0.0]);
    }

    #[test]
    fn thousand_sprites_collapse_to_atlas_count_draws() {
        let sprites: Vec<SpriteInstance> = (0..1000)
            .map(|i| textured(AtlasId((i % 2) as u32)))
            .collect();
        let batches = build_batches(&sprites);
        assert_eq!(
            batches.len(),
            2,
            "one draw per atlas, regardless of sprite count"
        );
        assert_eq!(batches[0].instances.len(), 500);
        assert_eq!(batches[1].instances.len(), 500);
    }

    #[test]
    fn solid_instance_uses_full_white_uv() {
        let gpu = GpuSpriteInstance::from_cpu(&solid());
        assert_eq!(gpu.uv_rect, [0.0, 0.0, 1.0, 1.0]);
        assert_eq!(gpu.flip, [1.0, 1.0]);
    }
}
