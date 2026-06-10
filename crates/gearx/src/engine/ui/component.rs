//! UI widget components. Each implements [`UiNode`] (a `rect()`
//! accessor); the renderer in v0.1b walks every widget query and
//! emits per-widget sprite + text draws. For now, `rect()` returns
//! the size at `(0, 0)`; callers pre-compute layout via
//! [`super::compute_anchored_rect`] before render.

use bevy_ecs::prelude::*;
use serde::{Deserialize, Serialize};

use crate::engine::content::text::TextComponent;
use crate::engine::ui::layout::{Rect, UiAnchor};

/// Layout + render contract for any UI widget. v0.1 only requires
/// `rect()`; v0.2 will extend with `render(&mut UiRenderer, ...)`.
pub trait UiNode {
    fn rect(&self) -> Rect;
}

#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UiLabel {
    pub text: TextComponent,
    pub anchor: UiAnchor,
    pub size: glam::Vec2,
}

impl UiNode for UiLabel {
    fn rect(&self) -> Rect {
        Rect {
            x: 0.0,
            y: 0.0,
            w: self.size.x,
            h: self.size.y,
        }
    }
}

#[derive(Component)]
pub struct UiButton {
    pub text: TextComponent,
    pub anchor: UiAnchor,
    pub size: glam::Vec2,
    /// Callback executed when the button is clicked. Receives mutable
    /// world access so it can spawn / despawn entities, transition
    /// state, etc. `Send + Sync` are required for Bevy 0.19's
    /// `Component` derive (parallel schedules). Not serialized —
    /// buttons are runtime-only and the callback is set in code.
    pub on_click: Box<dyn FnMut(&mut World) + Send + Sync>,
}

impl std::fmt::Debug for UiButton {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UiButton")
            .field("text", &self.text)
            .field("anchor", &self.anchor)
            .field("size", &self.size)
            .field("on_click", &"<fn>")
            .finish()
    }
}

impl UiNode for UiButton {
    fn rect(&self) -> Rect {
        Rect {
            x: 0.0,
            y: 0.0,
            w: self.size.x,
            h: self.size.y,
        }
    }
}

/// `PartialEq` is intentionally NOT derived: comparing function
/// pointers only compares addresses, which is non-deterministic
/// across codegen units. Widgets that need equality should be tested
/// field-by-field, ignoring the callback.
#[derive(Component, Clone, Debug, Serialize, Deserialize)]
pub struct UiSlider {
    pub anchor: UiAnchor,
    pub size: glam::Vec2,
    /// 0.0..=1.0.
    pub value: f32,
    /// Function pointer; raw function pointers don't implement
    /// `Serialize` / `Deserialize`, so the field is skipped and
    /// reconstructed at runtime.
    #[serde(skip, default)]
    pub on_change: Option<SliderCallback>,
}

/// Plain function pointer (no captures) so `UiSlider` can stay
/// `Clone + Serialize`. v0.2 will route changes through the
/// [`super::UiEventQueue`] instead.
pub type SliderCallback = fn(&mut World, f32);

impl UiNode for UiSlider {
    fn rect(&self) -> Rect {
        Rect {
            x: 0.0,
            y: 0.0,
            w: self.size.x,
            h: self.size.y,
        }
    }
}

#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UiPanel {
    pub anchor: UiAnchor,
    pub size: glam::Vec2,
    pub background: [f32; 4],
    /// `bevy_ecs::Entity` doesn't implement `Serialize` /
    /// `Deserialize`; the children list is reconstructed at scene
    /// load time by looking up the panel's child entity list.
    #[serde(skip, default)]
    pub children: Vec<bevy_ecs::entity::Entity>,
}

impl UiNode for UiPanel {
    fn rect(&self) -> Rect {
        Rect {
            x: 0.0,
            y: 0.0,
            w: self.size.x,
            h: self.size.y,
        }
    }
}
