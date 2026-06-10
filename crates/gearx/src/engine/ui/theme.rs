//! Global UI styling resource. v0.1: a handful of color slots and a
//! default font size. Widgets look up the theme via
//! `world.resource::<UiTheme>()` at render time, so the theme can be
//! hot-swapped (e.g. dark/light mode toggle in v0.2).

use bevy_ecs::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Resource, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UiTheme {
    /// Window / panel background.
    pub background: [f32; 4],
    /// Default text / icon color.
    pub foreground: [f32; 4],
    /// Hovered widget tint.
    pub hover: [f32; 4],
    /// Pressed widget tint.
    pub pressed: [f32; 4],
    /// Default text size in pixels (used when a `TextComponent` doesn't
    /// override `size_px`).
    pub font_size_px: f32,
    /// Default padding around widget contents in pixels.
    pub padding: f32,
}

impl Default for UiTheme {
    fn default() -> Self {
        Self {
            background: [0.10, 0.10, 0.10, 0.85],
            foreground: [1.0, 1.0, 1.0, 1.0],
            hover: [0.20, 0.20, 0.30, 0.95],
            pressed: [0.30, 0.40, 0.60, 1.00],
            font_size_px: 18.0,
            padding: 8.0,
        }
    }
}
