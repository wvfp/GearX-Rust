//! Render unit: 16×16 = 256 tiles. v0.1 keeps this as plain data
//! (no GPU upload); the renderer will plug the chunk into the
//! sprite pipeline in v0.1b.

use bevy_ecs::prelude::*;

use super::data::Tile;

/// One `TilemapChunk` is `CHUNK_SIZE × CHUNK_SIZE` tiles sliced
/// out of a `TileLayer`. The chunk is the unit the renderer
/// iterates: every chunk becomes at most one `set_bind_group` +
/// many `draw_indexed` calls.
#[derive(Component, Clone, Debug, PartialEq)]
pub struct TilemapChunk {
    /// Layer index in `Tilemap::layers`. v0.1: one layer per chunk
    /// (no z-stacking within a chunk).
    pub layer: usize,
    /// Chunk coordinates in the layer grid. `(0, 0)` is the
    /// top-left chunk.
    pub chunk_x: i32,
    pub chunk_y: i32,
    /// Row-major tiles, length `CHUNK_SIZE * CHUNK_SIZE`.
    pub tiles: Vec<Tile>,
}

/// Side length of a tilemap chunk. 16×16 = 256 tiles, the sweet
/// spot for one `set_bind_group` + per-tile `draw_indexed` calls.
pub const CHUNK_SIZE: u32 = 16;

impl TilemapChunk {
    /// Empty chunk at the given coordinates.
    pub fn new(layer: usize, chunk_x: i32, chunk_y: i32) -> Self {
        Self {
            layer,
            chunk_x,
            chunk_y,
            tiles: vec![Tile::empty(); (CHUNK_SIZE * CHUNK_SIZE) as usize],
        }
    }

    /// Slice a `TileLayer` into a `TilemapChunk`. Out-of-bounds
    /// tiles become `Tile::empty()` so the chunk can be rendered
    /// without further bounds checks.
    pub fn slice_from(
        layer_tiles: &[Tile],
        layer_width: u32,
        layer_height: u32,
        chunk_x: i32,
        chunk_y: i32,
    ) -> Self {
        let mut chunk = Self::new(0, chunk_x, chunk_y);
        for cy in 0..CHUNK_SIZE {
            for cx in 0..CHUNK_SIZE {
                let wx = chunk_x * CHUNK_SIZE as i32 + cx as i32;
                let wy = chunk_y * CHUNK_SIZE as i32 + cy as i32;
                if wx < 0 || wy < 0 || wx >= layer_width as i32 || wy >= layer_height as i32 {
                    continue;
                }
                let src = (wy as u32 * layer_width + wx as u32) as usize;
                if let Some(t) = layer_tiles.get(src) {
                    let dst = (cy * CHUNK_SIZE + cx) as usize;
                    chunk.tiles[dst] = *t;
                }
            }
        }
        chunk
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::content::tilemap::data::{Tile, TileLayer};

    #[test]
    fn new_chunk_is_all_empty() {
        let c = TilemapChunk::new(0, 0, 0);
        assert_eq!(c.tiles.len(), (CHUNK_SIZE * CHUNK_SIZE) as usize);
        for t in &c.tiles {
            assert_eq!(*t, Tile::empty());
        }
    }

    #[test]
    fn chunk_slices_layer_correctly() {
        let mut layer = TileLayer::new(20, 20);
        for y in 0..20 {
            for x in 0..20 {
                layer.set(x, y, Tile::new(y * 20 + x));
            }
        }
        let chunk = TilemapChunk::slice_from(&layer.tiles, 20, 20, 0, 0);
        assert_eq!(chunk.tiles.len(), (CHUNK_SIZE * CHUNK_SIZE) as usize);
        assert_eq!(chunk.tiles[0].id, 0); // (0, 0)
        assert_eq!(chunk.tiles[1].id, 1); // (1, 0)
                                          // (0, 1) is index CHUNK_SIZE. The layer is 20-wide, so the id
                                          // formula `y*20 + x` gives 1*20 + 0 = 20 (NOT CHUNK_SIZE).
        assert_eq!(chunk.tiles[CHUNK_SIZE as usize].id, 20);
        // (1, 1) is index CHUNK_SIZE + 1; id = 1*20 + 1 = 21.
        assert_eq!(chunk.tiles[CHUNK_SIZE as usize + 1].id, 21);
        // Last tile (15, 15); id = 15*20 + 15 = 315.
        let last = CHUNK_SIZE as usize * CHUNK_SIZE as usize - 1;
        assert_eq!(chunk.tiles[last].id, 315);
    }

    #[test]
    fn chunk_out_of_bounds_fills_empty() {
        let layer = TileLayer::new(5, 5);
        let chunk = TilemapChunk::slice_from(&layer.tiles, 5, 5, -1, -1);
        for t in &chunk.tiles {
            assert_eq!(*t, Tile::empty());
        }
    }

    #[test]
    fn chunk_partial_overlap_keeps_layer_tiles() {
        let mut layer = TileLayer::new(5, 5);
        for x in 0..5 {
            layer.set(x, 0, Tile::new(99));
        }
        // Chunk (0, 0) covers layer rows 0..16, cols 0..16.
        // Only row 0 is in the layer.
        let chunk = TilemapChunk::slice_from(&layer.tiles, 5, 5, 0, 0);
        // Row 0 of the chunk corresponds to row 0 of the layer → all 99s.
        for cx in 0..5 {
            let idx = cx as usize;
            assert_eq!(chunk.tiles[idx].id, 99);
        }
        // Column 5..15 in row 0 are out of bounds → empty.
        for cx in 5..CHUNK_SIZE {
            let idx = cx as usize;
            assert_eq!(chunk.tiles[idx], Tile::empty());
        }
    }
}
