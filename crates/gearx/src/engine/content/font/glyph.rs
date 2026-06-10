//! Per-glyph layout information. `region` is the slot the glyph occupies
//! in the eventual GPU atlas; v0.1 keeps the UV rectangle as a
//! placeholder because the real atlas is uploaded by the renderer in
//! v0.1b. `advance` and `bearing` are the CPU-side layout data the
//! [`super::FontAtlas`] caller already needs for text measurement.

use serde::{Deserialize, Serialize};

use crate::engine::render::atlas::AtlasRegion;

#[derive(Copy, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GlyphInfo {
    /// Slot the glyph occupies in the GPU atlas. `uv_rect` is a
    /// placeholder until the renderer uploads the atlas; `pixel_size`
    /// is always populated.
    pub region: AtlasRegion,
    /// Horizontal advance in pixels — where the next glyph starts.
    pub advance: f32,
    /// Bearing (offset from baseline to top-left of glyph) in pixels.
    /// `(x, y)`.
    pub bearing: (f32, f32),
}
