//! Game content layers: tilemap, font, text.
//!
//! All layers are CPU-only at their data plane; GPU upload happens
//! in their respective renderer modules. Tilemap rendering reuses
//! the M2.3 sprite pipeline; text rendering reuses the texture
//! atlas for glyph caches.

pub mod font;
pub mod text;
pub mod tilemap;
