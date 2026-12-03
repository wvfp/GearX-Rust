//! Tile data structures. `Tile.id: u32` is intentionally abstract:
//! 2D games map id → `AtlasRegion`; 3D games would map id →
//! `MaterialHandle` / mesh. Same enum either way.

use serde::{Deserialize, Serialize};

use crate::engine::render::atlas::AtlasId;

/// A single cell of a `TileLayer`.
///
/// `id == 0` is reserved for the "empty" tile (no draw, no
/// collision). `solid` is a hint to the AABB query layer; it does
/// not imply any visual property.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Tile {
    pub id: u32,
    /// `true` = solid for AABB collision queries.
    pub solid: bool,
}

impl Tile {
    /// Empty tile — no draw, no collision. Same as `Default::default()`.
    pub fn empty() -> Self {
        Self {
            id: 0,
            solid: false,
        }
    }

    /// Non-solid tile with the given id.
    pub fn new(id: u32) -> Self {
        Self { id, solid: false }
    }

    /// Solid tile with the given id.
    pub fn solid_with_id(id: u32) -> Self {
        Self { id, solid: true }
    }
}

/// A single layer of a `Tilemap` — a 2D grid of tiles stored in
/// row-major order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TileLayer {
    /// Row-major tiles: `tiles[row * width + col]`.
    pub tiles: Vec<Tile>,
    pub width: u32,
    pub height: u32,
    /// Atlas pixel size of one tile. v0.1: assume every layer in a
    /// tilemap uses the same per-tile size; v0.2 lets layers vary.
    pub tile_size_px: (u32, u32),
}

impl TileLayer {
    /// Build a layer of `width × height` empty tiles with the
    /// default 16×16 pixel size.
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            tiles: vec![Tile::empty(); (width * height) as usize],
            width,
            height,
            tile_size_px: (16, 16),
        }
    }

    /// Read-only access to a single tile. Returns `None` if `(x, y)`
    /// is out of bounds — handy for queries that walk edges.
    pub fn get(&self, x: u32, y: u32) -> Option<&Tile> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let idx = (y * self.width + x) as usize;
        self.tiles.get(idx)
    }

    /// Set a single tile. Out-of-bounds writes are silently dropped
    /// (matches the `get` semantics).
    pub fn set(&mut self, x: u32, y: u32, tile: Tile) {
        if x < self.width && y < self.height {
            let idx = (y * self.width + x) as usize;
            if let Some(t) = self.tiles.get_mut(idx) {
                *t = tile;
            }
        }
    }

    /// Total tile count (`width * height`).
    pub fn len(&self) -> usize {
        self.tiles.len()
    }

    /// `true` when the layer has no tiles.
    pub fn is_empty(&self) -> bool {
        self.tiles.is_empty()
    }
}

/// A whole tilemap: a name, an ordered stack of layers, and the
/// atlas all layers share.
///
/// v0.1 uses one atlas per tilemap; v0.2 may let layers reference
/// different atlases.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tilemap {
    pub name: String,
    pub layers: Vec<TileLayer>,
    /// Atlas containing the tile textures. v0.1: single atlas for
    /// all layers.
    pub atlas: AtlasId,
    /// Tile size in *world* units (e.g. `1.0` = 1 metre).
    pub tile_size_world: f32,
}

impl Tilemap {
    pub fn new(name: impl Into<String>, atlas: AtlasId, tile_size_world: f32) -> Self {
        Self {
            name: name.into(),
            layers: Vec::new(),
            atlas,
            tile_size_world,
        }
    }

    pub fn add_layer(&mut self, layer: TileLayer) {
        self.layers.push(layer);
    }
}

// ---------------------------------------------------------------------------
// Unit tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tile_empty_has_zero_id() {
        assert_eq!(Tile::empty().id, 0);
        assert!(!Tile::empty().solid);
    }

    #[test]
    fn tile_solid_with_id_sets_both() {
        let t = Tile::solid_with_id(42);
        assert_eq!(t.id, 42);
        assert!(t.solid);
    }

    #[test]
    fn layer_default_is_all_empty() {
        let l = TileLayer::new(3, 2);
        assert_eq!(l.len(), 6);
        for t in &l.tiles {
            assert_eq!(*t, Tile::empty());
        }
    }

    #[test]
    fn layer_set_get_roundtrip() {
        let mut l = TileLayer::new(4, 3);
        l.set(1, 2, Tile::solid_with_id(7));
        assert_eq!(l.get(1, 2).copied(), Some(Tile { id: 7, solid: true }));
        assert_eq!(l.get(0, 0).copied(), Some(Tile::empty()));
        assert!(l.get(10, 10).is_none());
    }

    #[test]
    fn layer_set_out_of_bounds_is_noop() {
        let mut l = TileLayer::new(2, 2);
        l.set(99, 99, Tile::solid_with_id(1));
        for t in &l.tiles {
            assert_eq!(*t, Tile::empty());
        }
    }

    #[test]
    fn tilemap_add_layer_increments() {
        let mut tm = Tilemap::new("level1", AtlasId(0), 1.0);
        tm.add_layer(TileLayer::new(2, 2));
        tm.add_layer(TileLayer::new(2, 2));
        assert_eq!(tm.layers.len(), 2);
        assert_eq!(tm.name, "level1");
        assert_eq!(tm.tile_size_world, 1.0);
    }
}
