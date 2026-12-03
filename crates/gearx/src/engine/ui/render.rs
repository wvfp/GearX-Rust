//! UI renderer: emits widget backgrounds as solid sprite instances so
//! they share the same 2D pipeline as sprites / tiles / text.

use bevy_ecs::prelude::*;

use crate::engine::render::sprite_system::SpriteInstance;
use crate::engine::ui::component::{UiButton, UiPanel};
use crate::engine::ui::layout::{compute_anchored_rect, Rect};
use crate::engine::ui::theme::UiTheme;

#[derive(Resource, Default, Debug)]
pub struct UiRenderer {
    /// Widgets drawn in the last `draw_frame` call.
    pub last_drawn_widgets: u32,
    /// Cumulative widgets drawn since startup.
    pub total_drawn_widgets: u64,
}

impl UiRenderer {
    /// v0.1 compatibility: just zeroes the per-frame counter.
    pub fn draw_frame(&mut self) {
        self.last_drawn_widgets = 0;
    }

    /// Walk UI components and emit solid instances for their
    /// backgrounds. The returned vec is meant to be appended to the
    /// sprite list before batching.
    ///
    /// `screen` is `(width, height)`; UI y grows downward while the
    /// engine world is y-up, so the converter flips it here.
    pub fn draw_world(&mut self, world: &mut World, screen: (f32, f32)) -> Vec<SpriteInstance> {
        let theme = world.get_resource::<UiTheme>().cloned().unwrap_or_default();
        let mut out = Vec::new();

        let mut panels = world.query::<&UiPanel>();
        for panel in panels.iter(world) {
            push_rect(
                &mut out,
                compute_anchored_rect(panel.anchor, panel.size, screen),
                screen,
                panel.background,
                0.9,
            );
        }

        let mut buttons = world.query::<&UiButton>();
        for button in buttons.iter(world) {
            push_rect(
                &mut out,
                compute_anchored_rect(button.anchor, button.size, screen),
                screen,
                theme.hover,
                0.95,
            );
        }

        // Labels have no background; the text pass consumes them.

        self.last_drawn_widgets = out.len() as u32;
        self.total_drawn_widgets += out.len() as u64;
        out
    }
}

fn push_rect(
    out: &mut Vec<SpriteInstance>,
    rect: Rect,
    screen: (f32, f32),
    color: [f32; 4],
    z: f32,
) {
    let center = glam::Vec2::new(rect.x + rect.w * 0.5, screen.1 - (rect.y + rect.h * 0.5));
    out.push(SpriteInstance::solid(
        center,
        glam::Vec2::new(rect.w, rect.h),
        color,
        z,
    ));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::ui::layout::UiAnchor;

    #[test]
    fn panels_become_solid_instances() {
        let mut world = World::new();
        world.spawn(UiPanel {
            anchor: UiAnchor::Center,
            size: glam::Vec2::new(100.0, 50.0),
            background: [0.1, 0.2, 0.3, 1.0],
            children: Vec::new(),
        });
        let mut renderer = UiRenderer::default();
        let instances = renderer.draw_world(&mut world, (800.0, 600.0));
        assert_eq!(instances.len(), 1);
        // Centred on (400, 300) screen -> (400, 300) y-up world.
        assert_eq!(instances[0].position, glam::Vec2::new(400.0, 300.0));
        assert_eq!(instances[0].region, None);
        assert_eq!(renderer.total_drawn_widgets, 1);
    }
}
