//! Text renderer. v0.1 is a pure-CPU measurement helper used by
//! layout code (e.g. centering, ellipsis). Real GPU drawing (one
//! sprite quad per glyph, sharing the M2.3 `TextureAtlas`) lives in
//! v0.1b.

use glam::Vec2;

use crate::engine::content::font::FontAtlas;
use crate::engine::render::atlas::AtlasId;
use crate::engine::render::sprite_system::SpriteInstance;

/// Measure the width of `text` in pixels when laid out with `font`.
///
/// v0.1: simple sum of `advance`. v0.1b adds kerning pairs. Missing
/// glyphs are rasterized on the fly with a placeholder `AtlasId(0)`;
/// real apps should pre-warm the atlas by calling
/// [`FontAtlas::get_or_rasterize`] for every needed `char` first.
pub fn text_measure_width(text: &str, font: &mut FontAtlas) -> f32 {
    let mut total = 0.0;
    for c in text.chars() {
        let g = font
            .glyphs
            .get(&c)
            .copied()
            .unwrap_or_else(|| font.get_or_rasterize(c, AtlasId(0)));
        total += g.advance;
    }
    total
}

/// Convert `text` into one sprite instance per glyph.
///
/// `origin` is the world-space baseline start, `size_px` the requested
/// pixel size (scaled relative to the atlas' rasterized size), and `z`
/// the draw layer. The glyph UVs come from `GlyphInfo::region`, so the
/// result shares the exact same instance layout as sprites / tiles / UI.
pub fn emit_text_instances(
    text: &str,
    font: &mut FontAtlas,
    origin: Vec2,
    size_px: f32,
    color: [f32; 4],
    z: f32,
) -> Vec<SpriteInstance> {
    let scale = if font.size_px > 0.0 {
        size_px / font.size_px
    } else {
        1.0
    };
    let mut pen_x = 0.0f32;
    let mut out = Vec::with_capacity(text.chars().count());

    for c in text.chars() {
        if c == '\n' {
            pen_x = 0.0;
            continue;
        }
        let glyph = font.get_or_rasterize(c, AtlasId(0));
        let w = glyph.region.pixel_size.0 as f32 * scale;
        let h = glyph.region.pixel_size.1 as f32 * scale;
        if w > 0.0 && h > 0.0 {
            let center = Vec2::new(
                origin.x + pen_x + glyph.bearing.0 * scale + w * 0.5,
                origin.y + glyph.bearing.1 * scale - h * 0.5,
            );
            out.push(SpriteInstance::textured(
                center,
                Vec2::new(w, h),
                color,
                z,
                glyph.region,
            ));
        }
        pen_x += glyph.advance * scale;
    }
    out
}
