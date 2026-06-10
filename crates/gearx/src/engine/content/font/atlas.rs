//! Font atlas: rasterize glyphs on demand, cache them. v0.1 CPU-only;
//! GPU upload is the renderer's job (v0.1b).
//!
//! `fontdue::Font` is `!Sync` (it keeps a cache of layout lookups
//! internally), so the `Font` is wrapped in an `Arc<parking_lot::Mutex>`
//! and locked only for the duration of a single `rasterize` call.

use std::collections::HashMap;
use std::sync::Arc;

use parking_lot::Mutex;

use super::glyph::GlyphInfo;
use crate::engine::render::atlas::{AtlasId, AtlasRegion};

pub struct FontAtlas {
    /// fontdue's `Font` is `!Sync`; lock for the duration of a rasterize.
    pub font: Arc<Mutex<fontdue::Font>>,
    /// Pixel size the atlas was rasterized at.
    pub size_px: f32,
    /// Vertical line height in pixels (driven by font metrics).
    pub line_height: f32,
    /// Cached rasterized glyphs. Key is `char`.
    pub glyphs: HashMap<char, GlyphInfo>,
}

impl FontAtlas {
    /// Construct from a parsed `fontdue::Font`. Caller loaded the bytes.
    pub fn new(font: fontdue::Font, size_px: f32) -> Self {
        // fontdue 0.9: `horizontal_line_metrics` returns
        // `Option<LineMetrics>`; fall back to a heuristic if absent.
        let line_height = font
            .horizontal_line_metrics(size_px)
            .map(|m| m.new_line_size)
            .unwrap_or(size_px * 1.2);
        Self {
            font: Arc::new(Mutex::new(font)),
            size_px,
            line_height,
            glyphs: HashMap::new(),
        }
    }

    /// Get the cached `GlyphInfo` for `c`, rasterizing on first request.
    ///
    /// `atlas_id` is the eventual GPU atlas the renderer will upload
    /// into. v0.1 stores it in the `GlyphInfo` so the renderer can
    /// look up the right `TextureView`; the UV rect itself is a
    /// placeholder until v0.1b.
    pub fn get_or_rasterize(&mut self, c: char, atlas_id: AtlasId) -> GlyphInfo {
        if let Some(g) = self.glyphs.get(&c) {
            return *g;
        }
        let metrics = {
            let font = self.font.lock();
            font.rasterize(c, self.size_px).0
        };
        let region = AtlasRegion {
            atlas_id,
            uv_rect: [0.0, 0.0, 1.0, 1.0],
            pixel_size: (metrics.width as u32, metrics.height as u32),
        };
        let info = GlyphInfo {
            region,
            advance: metrics.advance_width,
            bearing: (metrics.xmin as f32, metrics.ymin as f32),
        };
        self.glyphs.insert(c, info);
        info
    }
}
