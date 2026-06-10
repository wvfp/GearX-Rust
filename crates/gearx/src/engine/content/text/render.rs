//! Text renderer. v0.1 is a pure-CPU measurement helper used by
//! layout code (e.g. centering, ellipsis). Real GPU drawing (one
//! sprite quad per glyph, sharing the M2.3 `TextureAtlas`) lives in
//! v0.1b.

use crate::engine::content::font::FontAtlas;
use crate::engine::render::atlas::AtlasId;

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
