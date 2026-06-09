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
    pub fn apply(&mut self, delta: InputDelta) {
        match delta {
            InputDelta::KeyPressed(k) => {
                if !self.keyboard.pressed.contains(&k) {
                    self.keyboard.pressed.push(k);
                }
                if !self.keyboard.just_pressed.contains(&k) {
                    self.keyboard.just_pressed.push(k);
                }
            }
            InputDelta::KeyReleased(k) => {
                self.keyboard.pressed.retain(|x| *x != k);
                if !self.keyboard.just_released.contains(&k) {
                    self.keyboard.just_released.push(k);
                }
            }
            InputDelta::MouseMoved { x, y } => {
                self.mouse.position = (x, y);
            }
            InputDelta::MouseDelta { dx, dy } => {
                self.mouse.delta.0 += dx;
                self.mouse.delta.1 += dy;
            }
            InputDelta::MouseButtonPressed(m) => {
                if !self.mouse.pressed.contains(&m) {
                    self.mouse.pressed.push(m);
                }
                if !self.mouse.just_pressed.contains(&m) {
                    self.mouse.just_pressed.push(m);
                }
            }
            InputDelta::MouseButtonReleased(m) => {
                self.mouse.pressed.retain(|x| *x != m);
                if !self.mouse.just_released.contains(&m) {
                    self.mouse.just_released.push(m);
                }
            }
            InputDelta::MouseScrolled { dx, dy } => {
                self.mouse.scroll.0 += dx;
                self.mouse.scroll.1 += dy;
            }
            InputDelta::GamepadConnected { name } => {
                self.gamepad.connected = true;
                self.gamepad.name = name;
            }
            InputDelta::GamepadDisconnected => {
                self.gamepad.connected = false;
                self.gamepad.pressed.clear();
                self.gamepad.just_pressed.clear();
                self.gamepad.just_released.clear();
            }
            InputDelta::GamepadButtonPressed(b) => {
                if !self.gamepad.pressed.contains(&b) {
                    self.gamepad.pressed.push(b);
                }
                if !self.gamepad.just_pressed.contains(&b) {
                    self.gamepad.just_pressed.push(b);
                }
            }
            InputDelta::GamepadButtonReleased(b) => {
                self.gamepad.pressed.retain(|x| *x != b);
                if !self.gamepad.just_released.contains(&b) {
                    self.gamepad.just_released.push(b);
                }
            }
            InputDelta::GamepadAxis {
                left_stick,
                right_stick,
                left_trigger,
                right_trigger,
            } => {
                self.gamepad.left_stick = left_stick;
                self.gamepad.right_stick = right_stick;
                self.gamepad.left_trigger = left_trigger;
                self.gamepad.right_trigger = right_trigger;
            }
        }
    }

    pub fn begin_frame(&mut self) {
        self.keyboard.just_pressed.clear();
        self.keyboard.just_released.clear();
        self.mouse.just_pressed.clear();
        self.mouse.just_released.clear();
        self.gamepad.just_pressed.clear();
        self.gamepad.just_released.clear();
        // delta 在每帧开头清零
        self.mouse.delta = (0.0, 0.0);
        self.mouse.scroll = (0.0, 0.0);
    }
}
