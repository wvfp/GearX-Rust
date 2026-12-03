//! Text demo: measure 5 strings at different sizes. v0.1b adds the
//! real render. The demo reuses the `tests/fixtures/fonts/DejaVuSans.ttf`
//! fixture bundled with the engine so it works out of the box.

use std::path::PathBuf;

use gearx::engine::content::font;
use gearx::engine::content::text::{text_measure_width, TextAlign, TextComponent};
use gearx::engine::render::atlas::AtlasId;

fn fixture_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../crates/gearx/tests/fixtures/fonts/DejaVuSans.ttf")
}

fn main() -> anyhow::Result<()> {
    let mut font = font::load_font(&fixture_path(), 16.0, AtlasId(0))?;
    println!(
        "text-demo: font size_px={} line_height={:.2}",
        font.size_px, font.line_height
    );

    for s in ["Hello", "GearX", "Sprite", "Text", "Engine"] {
        let w = text_measure_width(s, &mut font);
        println!("  {:<10} → width = {:.1}px", s, w);
    }
    let mut tc = TextComponent::new("default");
    tc.size_px = 20.0;
    tc.align = TextAlign::Center;
    println!(
        "TextComponent: content={:?} size_px={} color={:?} align={:?}",
        tc.content, tc.size_px, tc.color, tc.align
    );

    Ok(())
}
