//! Tile-based maps. v0.1: data plane only — chunk slicing, JSON
//! loader, and a stub renderer that counts draw calls. v0.1b wires
//! chunks into the sprite pipeline so the renderer produces real
//! `set_bind_group` + `draw_indexed` traffic.

mod chunk;
mod data;
mod loader;
mod render;

pub use chunk::{TilemapChunk, CHUNK_SIZE};
pub use data::{Tile, TileLayer, Tilemap};
pub use loader::{load_tilemap, save_tilemap};
pub use render::{emit_chunk_instances, TilemapRenderer};
