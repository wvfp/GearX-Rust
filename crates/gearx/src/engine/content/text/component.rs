//! HUD text. A `TextComponent` describes the *what* and *style* of a
//! text element; the *font* itself is a `FontAtlas` resource looked
//! up at render time. This split keeps the ECS data small (no font
//! bytes per entity) and lets multiple text entities share a single
//! rasterized atlas.

use bevy_ecs::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TextAlign {
    Left,
    Center,
    Right,
}

#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TextComponent {
    /// The text content. Anything that fits in a `String`.
    pub content: String,
    /// Pixel size to render at. The actual font lookup multiplies
    /// this with the `FontAtlas::size_px` baseline.
    pub size_px: f32,
    /// Linear RGBA color in `[0, 1]`.
    pub color: [f32; 4],
    pub align: TextAlign,
}

impl TextComponent {
    /// Build a new `TextComponent` with sensible defaults:
    /// 16 px, white, left-aligned.
    pub fn new(content: impl Into<String>) -> Self {
        Self {
            content: content.into(),
            size_px: 16.0,
            color: [1.0; 4],
            align: TextAlign::Left,
        }
    }
}
