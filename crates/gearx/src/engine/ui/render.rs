//! UI renderer. v0.1: stub that exposes a draw counter for tests.
//! v0.1b walks `UiButton` / `UiLabel` / `UiPanel` queries and emits
//! per-widget sprite + text draws through the M2.3 sprite pipeline.

use bevy_ecs::prelude::*;

#[derive(Resource, Default, Debug)]
pub struct UiRenderer {
    /// Widgets drawn in the last `draw_frame` call.
    pub last_drawn_widgets: u32,
    /// Cumulative widgets drawn since startup.
    pub total_drawn_widgets: u64,
}

impl UiRenderer {
    /// v0.1: no GPU integration; just zeros the per-frame counter.
    /// v0.1b will iterate every widget query, compute the rect via
    /// `compute_anchored_rect`, and emit sprite + text draws.
    pub fn draw_frame(&mut self) {
        self.last_drawn_widgets = 0;
    }
}
