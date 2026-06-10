//! TTF/OTF font support. CPU-side glyph rasterization via `fontdue`; the
//! atlas is a CPU cache, GPU upload is the renderer's job (v0.1b).
//!
//! Entry points:
//! - [`FontAtlas`] — wraps a parsed `fontdue::Font` + a glyph cache.
//! - [`GlyphInfo`] — per-glyph layout metrics (advance, bearing, UV region).
//! - [`load_font`] — read a TTF/OTF file from disk and build a `FontAtlas`.

mod atlas;
mod glyph;
mod loader;

pub use atlas::FontAtlas;
pub use glyph::GlyphInfo;
pub use loader::load_font;
