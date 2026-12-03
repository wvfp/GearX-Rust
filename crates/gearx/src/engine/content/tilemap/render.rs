//! Tilemap renderer: v0.1 stub.
//!
//! The real implementation lands in v0.1b — it will walk every
//! non-empty tile in the chunk, look up the matching `AtlasRegion`,
//! and emit one `set_bind_group` + many `draw_indexed` calls per
//! chunk via the sprite pipeline.
//!
//! For now `TilemapRenderer` is a `Resource` that just counts how
//! many chunks were drawn. Tests assert on the counter.

use bevy_ecs::prelude::*;
use glam::Vec2;

use crate::engine::content::tilemap::chunk::{TilemapChunk, CHUNK_SIZE};
use crate::engine::render::atlas::{AtlasRegion, AtlasRegistry};
use crate::engine::render::sprite_system::SpriteInstance;

/// Convert a chunk into sprite instances for the shared 2D pipeline.
///
/// `region_for_id` maps the abstract `Tile::id` to an atlas region;
/// returning `None` skips that tile. `origin` is the world-space
/// top-left corner, `tile_world_size` the size of one tile in world
/// units, and `z` the draw layer. Screen-space y grows downward here
/// (tilemaps are authored top-left first); the caller's camera is
/// expected to match.
pub fn emit_chunk_instances(
    chunk: &TilemapChunk,
    origin: Vec2,
    tile_world_size: f32,
    z: f32,
    region_for_id: impl Fn(u32) -> Option<AtlasRegion>,
) -> Vec<SpriteInstance> {
    let mut out = Vec::new();
    let base_x = chunk.chunk_x * CHUNK_SIZE as i32;
    let base_y = chunk.chunk_y * CHUNK_SIZE as i32;
    for (idx, tile) in chunk.tiles.iter().enumerate() {
        if tile.id == 0 {
            continue;
        }
        let Some(region) = region_for_id(tile.id) else {
            continue;
        };
        let cx = (idx as u32 % CHUNK_SIZE) as i32;
        let cy = (idx as u32 / CHUNK_SIZE) as i32;
        let tx = (base_x + cx) as f32;
        let ty = (base_y + cy) as f32;
        let center = Vec2::new(
            origin.x + (tx + 0.5) * tile_world_size,
            origin.y - (ty + 0.5) * tile_world_size,
        );
        out.push(SpriteInstance::textured(
            center,
            Vec2::splat(tile_world_size),
            [1.0; 4],
            z,
            region,
        ));
    }
    out
}

/// Stub renderer. Holds counters useful for unit tests; the
/// actual GPU draw is `todo!()`-equivalent (i.e. "next milestone").
#[derive(Resource, Default, Debug, Clone)]
pub struct TilemapRenderer {
    /// Chunks submitted to `draw_chunk` since startup.
    pub drawn_chunks: u64,
    /// Tiles that were non-empty in the last `draw_chunk` call.
    pub last_drawn_tiles: u32,
}

impl TilemapRenderer {
    /// v0.1 stub: counts the chunk + its non-empty tiles, but
    /// doesn't touch the GPU. v0.1b will replace this body with a
    /// per-tile sprite-pipeline emission.
    pub fn draw_chunk(&mut self, chunk: &TilemapChunk, _atlas: &AtlasRegistry) {
        self.last_drawn_tiles = chunk.tiles.iter().filter(|t| t.id != 0).count() as u32;
        self.drawn_chunks += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::content::tilemap::data::Tile;
    use crate::engine::render::atlas::{AtlasGpu, AtlasId, AtlasRegistry};
    use std::collections::HashMap;

    fn empty_registry() -> AtlasRegistry {
        let mut r = AtlasRegistry::default();
        r.register(AtlasGpu {
            texture: None,
            view: None,
            sampler: None,
            regions: HashMap::new(),
        });
        r
    }

    #[test]
    fn draw_chunk_counts_non_empty_tiles() {
        let r = empty_registry();
        let mut chunk = TilemapChunk::new(0, 0, 0);
        chunk.tiles[0] = Tile::new(1);
        chunk.tiles[5] = Tile::new(2);
        let mut renderer = TilemapRenderer::default();
        renderer.draw_chunk(&chunk, &r);
        assert_eq!(renderer.drawn_chunks, 1);
        assert_eq!(renderer.last_drawn_tiles, 2);
    }

    #[test]
    fn draw_chunk_empty_chunk_count_is_zero_tiles() {
        let r = empty_registry();
        let chunk = TilemapChunk::new(0, 0, 0);
        let mut renderer = TilemapRenderer::default();
        renderer.draw_chunk(&chunk, &r);
        assert_eq!(renderer.drawn_chunks, 1);
        assert_eq!(renderer.last_drawn_tiles, 0);
    }

    #[test]
    fn emit_chunk_instances_skips_empty_tiles() {
        let mut chunk = TilemapChunk::new(0, 0, 0);
        chunk.tiles[0] = Tile::new(1);
        chunk.tiles[1] = Tile::new(2);
        let region = AtlasRegion::full(AtlasId(0), (16, 16));
        let instances = emit_chunk_instances(&chunk, Vec2::ZERO, 1.0, 0.0, |_id| Some(region));
        assert_eq!(instances.len(), 2);
        // Tile (0,0) centres at (0.5, -0.5) in y-up world space.
        assert_eq!(instances[0].position, Vec2::new(0.5, -0.5));
        assert_eq!(instances[1].position, Vec2::new(1.5, -0.5));
    }

    #[test]
    fn emit_chunk_instances_respects_unknown_ids() {
        let mut chunk = TilemapChunk::new(0, 0, 0);
        chunk.tiles[0] = Tile::new(9);
        let instances = emit_chunk_instances(&chunk, Vec2::ZERO, 1.0, 0.0, |_| None);
        assert!(instances.is_empty());
    }
}
