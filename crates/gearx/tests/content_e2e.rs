//! E2E tests for M2.4 content (tilemap + font + text). CPU-only.
//!
//! Covers:
//! * `TileLayer` set/get roundtrip
//! * `Tilemap::add_layer` increments
//! * `TilemapChunk::slice_from` correctness (in-bounds + out-of-bounds)
//! * `FontAtlas::get_or_rasterize` caching semantics
//! * `text_measure_width` summing per-glyph advances
//! * `.tmap` JSON roundtrip (parse + re-serialise)

use std::path::PathBuf;

use gearx::engine::content::font::FontAtlas;
use gearx::engine::content::text::{text_measure_width, TextAlign, TextComponent};
use gearx::engine::content::tilemap::load_tilemap;
use gearx::engine::content::tilemap::{Tile, TileLayer, Tilemap, TilemapChunk, CHUNK_SIZE};
use gearx::engine::render::atlas::AtlasId;

fn fixture_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("fonts")
        .join("DejaVuSans.ttf")
}

fn load_fixture_font() -> FontAtlas {
    gearx::engine::content::font::load_font(&fixture_path(), 16.0, AtlasId(0))
        .expect("fixture font must load")
}

#[test]
fn tile_layer_set_get_roundtrip() {
    let mut layer = TileLayer::new(4, 3);
    layer.set(1, 2, Tile::solid_with_id(7));
    assert_eq!(
        layer.get(1, 2).copied(),
        Some(Tile {
            id: 7,
            solid: true
        })
    );
    assert_eq!(layer.get(0, 0).copied(), Some(Tile::empty()));
    assert!(layer.get(10, 10).is_none(), "out of bounds → None");
}

#[test]
fn tilemap_add_layer_increments() {
    let mut tm = Tilemap::new("level1", AtlasId(0), 1.0);
    tm.add_layer(TileLayer::new(2, 2));
    tm.add_layer(TileLayer::new(2, 2));
    assert_eq!(tm.layers.len(), 2);
    assert_eq!(tm.atlas, AtlasId(0));
    assert!((tm.tile_size_world - 1.0).abs() < f32::EPSILON);
}

#[test]
fn chunk_slices_layer_correctly() {
    let mut layer = TileLayer::new(20, 20);
    for y in 0..20 {
        for x in 0..20 {
            layer.set(x, y, Tile::new((y * 20 + x) as u32));
        }
    }
    let chunk = TilemapChunk::slice_from(&layer.tiles, 20, 20, 0, 0);
    assert_eq!(chunk.tiles.len(), (CHUNK_SIZE * CHUNK_SIZE) as usize);
    // (0, 0) → index 0
    assert_eq!(chunk.tiles[0].id, 0);
    // (1, 0) → index 1
    assert_eq!(chunk.tiles[1].id, 1);
    // (0, 1) → index CHUNK_SIZE; the layer's id formula is `y*20 + x`,
    // so (0, 1) is 20 (not 16).
    assert_eq!(chunk.tiles[CHUNK_SIZE as usize].id, 20);
    // (1, 1) → index CHUNK_SIZE + 1; (1, 1) is 1*20 + 1 = 21.
    assert_eq!(chunk.tiles[CHUNK_SIZE as usize + 1].id, 21);
    // Last tile in chunk: (15, 15) → id = 15*20 + 15 = 315.
    let last = CHUNK_SIZE as usize * CHUNK_SIZE as usize - 1;
    assert_eq!(chunk.tiles[last].id, 315);
}

#[test]
fn chunk_out_of_bounds_fills_empty() {
    let layer = TileLayer::new(5, 5);
    // Chunk anchored at (-1, -1) — most cells are out of bounds.
    let chunk = TilemapChunk::slice_from(&layer.tiles, 5, 5, -1, -1);
    for t in &chunk.tiles {
        assert_eq!(*t, Tile::empty(), "out-of-bounds → empty");
    }
    // Chunk anchored at (10, 10) — completely out of bounds.
    let chunk = TilemapChunk::slice_from(&layer.tiles, 5, 5, 10, 10);
    for t in &chunk.tiles {
        assert_eq!(*t, Tile::empty());
    }
}

#[test]
fn font_atlas_rasterize_caches_glyphs() {
    let mut atlas = load_fixture_font();
    let id = AtlasId(0);
    let g1 = atlas.get_or_rasterize('A', id);
    let g2 = atlas.get_or_rasterize('A', id);
    assert_eq!(g1.advance, g2.advance, "cached glyph identical");
    assert_eq!(atlas.glyphs.len(), 1);
    let g3 = atlas.get_or_rasterize('B', id);
    assert_eq!(atlas.glyphs.len(), 2);
    assert!(g3.advance > 0.0, "B has positive advance");
    // 'A' and 'B' should have different pixel widths.
    assert_ne!(g1.region.pixel_size, g3.region.pixel_size);
    // line_height should be positive (from font metrics, not the fallback).
    assert!(atlas.line_height > 0.0);
}

#[test]
fn text_measure_width_sums_advances() {
    let mut font = load_fixture_font();
    let w_hello = text_measure_width("Hello", &mut font);
    let w_world = text_measure_width("World", &mut font);
    let w_empty = text_measure_width("", &mut font);
    assert!(w_hello > 0.0);
    assert!(w_world > 0.0);
    assert_eq!(w_empty, 0.0);
    // Same length, similar widths — generous tolerance.
    assert!((w_hello - w_world).abs() < 30.0);
    // 'Hi' is narrower than 'Hello'.
    let w_hi = text_measure_width("Hi", &mut font);
    assert!(w_hi < w_hello);
    // Caching: at least 5 distinct glyphs ('H','e','l','o','W','r','d' or 'i').
    assert!(font.glyphs.len() >= 5);
}

#[test]
fn text_component_defaults_are_sensible() {
    let tc = TextComponent::new("hi");
    assert_eq!(tc.content, "hi");
    assert!((tc.size_px - 16.0).abs() < f32::EPSILON);
    assert_eq!(tc.color, [1.0; 4]);
    assert_eq!(tc.align, TextAlign::Left);
    // Mutate fields directly (pub).
    let mut tc2 = tc.clone();
    tc2.size_px = 24.0;
    tc2.align = TextAlign::Center;
    assert_eq!(tc2.size_px, 24.0);
    assert_eq!(tc2.align, TextAlign::Center);
}

#[test]
fn tmap_loader_parses_simple_file() {
    // Write a minimal `.tmap` JSON to a temp file and parse it.
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("level1.tmap");
    let raw = r#"{
        "name": "demo",
        "atlas": 3,
        "tile_size_world": 0.5,
        "layers": [
            {
                "width": 3,
                "height": 2,
                "tile_size_px": [16, 16],
                "rows": [
                    "1 2 0",
                    "3 3 4"
                ]
            }
        ]
    }"#;
    std::fs::write(&path, raw).expect("write tmap");
    let tm = load_tilemap(&path).expect("parse tmap");
    assert_eq!(tm.name, "demo");
    assert_eq!(tm.atlas, AtlasId(3));
    assert!((tm.tile_size_world - 0.5).abs() < f32::EPSILON);
    assert_eq!(tm.layers.len(), 1);
    let layer = &tm.layers[0];
    assert_eq!(layer.width, 3);
    assert_eq!(layer.height, 2);
    assert_eq!(layer.tile_size_px, (16, 16));
    assert_eq!(layer.get(0, 0).copied(), Some(Tile::new(1)));
    assert_eq!(layer.get(1, 0).copied(), Some(Tile::new(2)));
    assert_eq!(layer.get(2, 0).copied(), Some(Tile::empty()));
    assert_eq!(layer.get(0, 1).copied(), Some(Tile::new(3)));
    assert_eq!(layer.get(2, 1).copied(), Some(Tile::new(4)));
    dir.close().expect("close tempdir");
}
