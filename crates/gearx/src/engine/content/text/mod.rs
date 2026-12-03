//! Text rendering. v0.1 ships a CPU-side `TextComponent` (so the
//! editor / scene format can describe HUD text) and a
//! [`text_measure_width`] helper that sums per-glyph advances.
//! Real GPU drawing walks the glyphs and emits one sprite quad per
//! glyph (v0.1b).

mod component;
mod render;

pub use component::{TextAlign, TextComponent};
pub use render::{emit_text_instances, text_measure_width};
