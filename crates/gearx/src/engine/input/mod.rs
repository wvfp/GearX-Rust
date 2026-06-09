//! Engine-level input abstraction.
//!
//! Winit events flow through `bridge::translate` into `InputState`
//! deltas. Business systems read `Res<InputState>` to query held /
//! just-pressed / axis state.

mod axis;
mod bridge;
mod button;
mod state;

pub mod gamepad;

pub use axis::Axis;
pub use bridge::InputDelta;
pub use button::{Button, GamepadButton, MouseButton};
pub use state::{GamepadState, InputState, KeyboardState, MouseState};

pub(crate) use bridge::translate;
