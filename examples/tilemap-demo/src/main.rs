//! Tilemap demo: 10×10 map, layer 0 = floor (id 1), layer 1 = walls
//! (id 2, solid). v0.1 prints the tilemap structure; v0.1b adds the
//! real render via the sprite pipeline.

use gearx::engine::content::tilemap::{Tile, TileLayer, Tilemap, TilemapChunk, CHUNK_SIZE};
use gearx::engine::render::atlas::AtlasId;

fn main() {
    let mut tm = Tilemap::new("demo", AtlasId(0), 1.0);
    let mut floor = TileLayer::new(10, 10);
    for y in 0..10 {
        for x in 0..10 {
            floor.set(x, y, Tile::new(1));
        }
    }
    let mut walls = TileLayer::new(10, 10);
    for x in 0..10 {
        walls.set(x, 0, Tile::solid_with_id(2));
        walls.set(x, 9, Tile::solid_with_id(2));
    }
    for y in 0..10 {
        walls.set(0, y, Tile::solid_with_id(2));
        walls.set(9, y, Tile::solid_with_id(2));
    }
    tm.add_layer(floor);
    tm.add_layer(walls);

    println!(
        "tilemap-demo: name={} layers={} tile_size_world={}",
        tm.name,
        tm.layers.len(),
        tm.tile_size_world
    );
    for (i, layer) in tm.layers.iter().enumerate() {
        println!(
            "  layer[{}]: {}x{}  tile_size_px={:?}",
            i, layer.width, layer.height, layer.tile_size_px
        );
    }

    // Slice the wall layer into chunks (10/16 = 1 chunk).
    let wall_layer = &tm.layers[1];
    let chunk =
        TilemapChunk::slice_from(&wall_layer.tiles, wall_layer.width, wall_layer.height, 0, 0);
    let solid_count = chunk.tiles.iter().filter(|t| t.solid).count();
    println!(
        "wall chunk(0,0): {}x{} tiles, {} solid (out of {})",
        CHUNK_SIZE,
        CHUNK_SIZE,
        solid_count,
        (CHUNK_SIZE * CHUNK_SIZE) as usize
    );
    println!("layer[1] center tile = {:?}", wall_layer.get(5, 5));
    println!("layer[1] corner tile = {:?}", wall_layer.get(0, 0));
}
