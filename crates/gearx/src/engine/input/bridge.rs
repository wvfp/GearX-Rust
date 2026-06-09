use winit::event::WindowEvent;

use super::button::MouseButton as MB;
use super::state::InputState;

#[derive(Debug, Clone)]
pub enum InputDelta {
    KeyPressed(winit::keyboard::KeyCode),
    KeyReleased(winit::keyboard::KeyCode),
    MouseMoved { x: f32, y: f32 },
    MouseDelta { dx: f32, dy: f32 },
    MouseButtonPressed(MB),
    MouseButtonReleased(MB),
    MouseScrolled { dx: f32, dy: f32 },
    GamepadConnected { name: String },
    GamepadDisconnected,
    GamepadButtonPressed(super::button::GamepadButton),
    GamepadButtonReleased(super::button::GamepadButton),
    GamepadAxis {
        left_stick: (f32, f32),
        right_stick: (f32, f32),
        left_trigger: f32,
        right_trigger: f32,
    },
}

pub(crate) fn translate(event: &WindowEvent) -> Vec<InputDelta> {
    let _ = event;
    Vec::new()
}

impl InputState {
    pub(crate) fn apply(&mut self, delta: InputDelta) {
        let _ = delta;
    }

    pub(crate) fn begin_frame(&mut self) {}
}
