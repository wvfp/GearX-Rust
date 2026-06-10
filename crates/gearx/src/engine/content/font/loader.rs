//! `.ttf` / `.otf` file loader. v0.1: just hand the bytes to fontdue
//! and build a `FontAtlas`. The `atlas_id` argument is stored in each
//! rasterized `GlyphInfo`; the GPU atlas is allocated by the renderer
//! (v0.1b).

use std::path::Path;

use anyhow::{Context, Result};

use super::atlas::FontAtlas;
use crate::engine::render::atlas::AtlasId;

/// Load a font from `path` at `size_px` and wrap it in a `FontAtlas`.
///
/// `_atlas` is accepted so the call site can declare which GPU atlas
/// the renderer will upload into. v0.1 stores the id in each glyph's
/// `AtlasRegion`; a future v0.2 may store it on `FontAtlas` directly.
pub fn load_font(path: &Path, size_px: f32, _atlas: AtlasId) -> Result<FontAtlas> {
    let bytes = std::fs::read(path).with_context(|| format!("read {}", path.display()))?;
    let font = fontdue::Font::from_bytes(bytes.as_slice(), fontdue::FontSettings::default())
        .map_err(|e| anyhow::anyhow!("fontdue parse {}: {}", path.display(), e))?;
    Ok(FontAtlas::new(font, size_px))
}
