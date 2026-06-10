//! UI anchoring + rect types. v0.1: anchor to a screen point + give a
//! size. Anchor is interpreted as the *center* of the rect (the
//! conventional UI default).

use glam::Vec2;
use serde::{Deserialize, Serialize};

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum UiAnchor {
    TopLeft,
    TopCenter,
    TopRight,
    CenterLeft,
    Center,
    CenterRight,
    BottomLeft,
    BottomCenter,
    BottomRight,
}

#[derive(Copy, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    /// Edge-inclusive point-in-rect test.
    pub fn contains(&self, p: Vec2) -> bool {
        p.x >= self.x && p.x <= self.x + self.w && p.y >= self.y && p.y <= self.y + self.h
    }
}

/// Compute a `Rect` from an `anchor` + `size` + screen `width`/`height`.
///
/// The anchor is treated as the **center** of the rect: a 100×50 rect
/// anchored at `Center` on a 800×600 screen is positioned at
/// `(350, 275)` with size `(100, 50)`.
pub fn compute_anchored_rect(anchor: UiAnchor, size: Vec2, screen: (f32, f32)) -> Rect {
    let (sw, sh) = screen;
    let cx = sw * 0.5;
    let cy = sh * 0.5;
    let (ox, oy) = match anchor {
        UiAnchor::TopLeft => (0.0, 0.0),
        UiAnchor::TopCenter => (cx, 0.0),
        UiAnchor::TopRight => (sw, 0.0),
        UiAnchor::CenterLeft => (0.0, cy),
        UiAnchor::Center => (cx, cy),
        UiAnchor::CenterRight => (sw, cy),
        UiAnchor::BottomLeft => (0.0, sh),
        UiAnchor::BottomCenter => (cx, sh),
        UiAnchor::BottomRight => (sw, sh),
    };
    Rect {
        x: ox - size.x * 0.5,
        y: oy - size.y * 0.5,
        w: size.x,
        h: size.y,
    }
}
