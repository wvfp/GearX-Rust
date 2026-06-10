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

use crate::engine::content::tilemap::chunk::TilemapChunk;
use crate::engine::render::atlas::AtlasRegistry;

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
}
