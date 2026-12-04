//! `.tmap` JSON loader. Custom format, not TMX — keeps v0.1 small.
//!
//! ## File format (`.tmap`)
//!
//! ```json
//! {
//!   "name": "level1",
//!   "atlas": 0,
//!   "tile_size_world": 1.0,
//!   "layers": [
//!     {
//!       "width": 4,
//!       "height": 3,
//!       "tile_size_px": [16, 16],
//!       "rows": [
//!         "0 0 1 0",
//!         "0 1 1 0",
//!         "0 0 0 0"
//!       ]
//!     }
//!   ]
//! }
//! ```
//!
//! Each row is a whitespace-separated list of tile ids. The
//! `solid` flag is parsed from a parallel `"solid"` matrix in v0.2;
//! v0.1 leaves every tile non-solid.

use std::path::Path;

use anyhow::{Context, Result};

use crate::engine::content::tilemap::data::{Tile, TileLayer, Tilemap};
use crate::engine::render::atlas::AtlasId;

#[derive(serde::Deserialize, serde::Serialize)]
struct TmapFile {
    name: String,
    atlas: u32,
    tile_size_world: f32,
    layers: Vec<TmapLayer>,
}

#[derive(serde::Deserialize, serde::Serialize)]
struct TmapLayer {
    width: u32,
    height: u32,
    /// Tuple `[tile_w, tile_h]` in atlas pixels.
    tile_size_px: (u32, u32),
    /// Row-major, each row is a whitespace-separated list of tile
    /// ids.
    rows: Vec<String>,
}

/// Load a tilemap from a `.tmap` JSON file.
pub fn load_tilemap(path: &Path) -> Result<Tilemap> {
    let raw = std::fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
    let file: TmapFile = serde_json::from_str(&raw)
        .with_context(|| format!("parse {} as tmap JSON", path.display()))?;
    let mut tm = Tilemap::new(file.name, AtlasId(file.atlas), file.tile_size_world);
    for l in file.layers {
        let mut layer = TileLayer::new(l.width, l.height);
        layer.tile_size_px = l.tile_size_px;
        for (y, row_str) in l.rows.iter().enumerate() {
            for (x, id_str) in row_str.split_whitespace().enumerate() {
                if x as u32 >= l.width || y as u32 >= l.height {
                    continue;
                }
                match id_str.parse::<u32>() {
                    Ok(id) => layer.set(x as u32, y as u32, Tile::new(id)),
                    Err(_) => {
                        // Unknown token — keep the cell empty.
                    }
                }
            }
        }
        tm.add_layer(layer);
    }
    Ok(tm)
}

/// Save a tilemap using the same `.tmap` JSON schema the loader reads.
pub fn save_tilemap(path: &Path, tilemap: &Tilemap) -> Result<()> {
    let file = TmapFile::from_tilemap(tilemap);
    let json = serde_json::to_string_pretty(&file).context("serialize tmap")?;
    std::fs::write(path, json).with_context(|| format!("write {}", path.display()))?;
    Ok(())
}

impl TmapFile {
    fn from_tilemap(tilemap: &Tilemap) -> Self {
        Self {
            name: tilemap.name.clone(),
            atlas: tilemap.atlas.0,
            tile_size_world: tilemap.tile_size_world,
            layers: tilemap
                .layers
                .iter()
                .map(|layer| {
                    let rows = (0..layer.height)
                        .map(|y| {
                            (0..layer.width)
                                .map(|x| {
                                    layer.get(x, y).map(|tile| tile.id).unwrap_or(0).to_string()
                                })
                                .collect::<Vec<_>>()
                                .join(" ")
                        })
                        .collect();
                    TmapLayer {
                        width: layer.width,
                        height: layer.height,
                        tile_size_px: layer.tile_size_px,
                        rows,
                    }
                })
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_and_load_roundtrip() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("level.tmap");

        let mut tilemap = Tilemap::new("level", AtlasId(3), 1.0);
        let mut layer = TileLayer::new(3, 2);
        layer.set(1, 0, Tile::new(7));
        tilemap.add_layer(layer);

        save_tilemap(&path, &tilemap).unwrap();
        let loaded = load_tilemap(&path).unwrap();

        assert_eq!(loaded.name, "level");
        assert_eq!(loaded.atlas, AtlasId(3));
        assert_eq!(loaded.layers.len(), 1);
        assert_eq!(loaded.layers[0].get(1, 0).unwrap().id, 7);
        assert_eq!(loaded.layers[0].get(0, 0).unwrap().id, 0);
    }
}
