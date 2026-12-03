use winit::dpi::PhysicalPosition;
use winit::event::{
    ButtonSource, ElementState, MouseButton as WinitMB, MouseScrollDelta, WindowEvent,
};
use winit::keyboard::PhysicalKey;

use super::button::MouseButton as MB;
use super::state::InputState;

#[derive(Debug, Clone)]
pub enum InputDelta {
    KeyPressed(winit::keyboard::KeyCode),
    KeyReleased(winit::keyboard::KeyCode),
    MouseMoved {
        x: f32,
        y: f32,
    },
    MouseDelta {
        dx: f32,
        dy: f32,
    },
    MouseButtonPressed(MB),
    MouseButtonReleased(MB),
    MouseScrolled {
        dx: f32,
        dy: f32,
    },
    GamepadConnected {
        name: String,
    },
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
    let mut deltas = Vec::new();
    match event {
        WindowEvent::KeyboardInput { event, .. } => {
            if let PhysicalKey::Code(code) = event.physical_key {
                match event.state {
                    ElementState::Pressed => deltas.push(InputDelta::KeyPressed(code)),
                    ElementState::Released => deltas.push(InputDelta::KeyReleased(code)),
                }
            }
        }
        WindowEvent::PointerMoved { position, .. } => {
            let PhysicalPosition { x, y } = position;
            deltas.push(InputDelta::MouseMoved {
                x: *x as f32,
                y: *y as f32,
            });
        }
        WindowEvent::PointerButton { state, button, .. } => {
            let mb = match button {
                ButtonSource::Mouse(WinitMB::Left) => MB::Left,
                ButtonSource::Mouse(WinitMB::Right) => MB::Right,
                ButtonSource::Mouse(WinitMB::Middle) => MB::Middle,
                ButtonSource::Mouse(WinitMB::Back) => MB::Back,
                ButtonSource::Mouse(WinitMB::Forward) => MB::Forward,
                _ => return deltas,
            };
            match state {
                ElementState::Pressed => deltas.push(InputDelta::MouseButtonPressed(mb)),
                ElementState::Released => deltas.push(InputDelta::MouseButtonReleased(mb)),
            }
        }
        WindowEvent::MouseWheel { delta, .. } => {
            let (dx, dy) = match delta {
                MouseScrollDelta::LineDelta(x, y) => (*x, *y),
                MouseScrollDelta::PixelDelta(p) => (p.x as f32, p.y as f32),
            };
            deltas.push(InputDelta::MouseScrolled { dx, dy });
        }
        _ => {}
    }
    deltas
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

    /// Clear per-frame edges after the frame ran. Same effect as
    /// [`Self::begin_frame`] but named for the runtime call order.
    pub fn end_frame(&mut self) {
        self.begin_frame();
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

#[cfg(test)]
mod tests {
    use super::*;
    use winit::dpi::PhysicalPosition;
    use winit::event::{ElementState, MouseScrollDelta, TouchPhase, WindowEvent};
    use winit::keyboard::{KeyCode, PhysicalKey};

    #[test]
    fn translate_keyboard_input_pressed() {
        // KeyEvent has platform-private fields on Windows; zeroed is the
        // only safe way to construct one in tests.
        let key_event: winit::event::KeyEvent = unsafe { std::mem::zeroed() };
        // overwrite the fields we care about via debug_assert that the
        // rest of the struct stays zeroed (no side effects on translate)
        let mut key_event = key_event;
        key_event.physical_key = PhysicalKey::Code(KeyCode::KeyW);
        key_event.state = ElementState::Pressed;

        let event = WindowEvent::KeyboardInput {
            device_id: None,
            event: key_event,
            is_synthetic: false,
        };
        let deltas = translate(&event);
        assert_eq!(deltas.len(), 1);
        match &deltas[0] {
            InputDelta::KeyPressed(k) => assert_eq!(*k, KeyCode::KeyW),
            _ => panic!("expected KeyPressed, got {:?}", deltas[0]),
        }
    }

    #[test]
    fn translate_mouse_wheel_pixel() {
        let event = WindowEvent::MouseWheel {
            device_id: None,
            delta: MouseScrollDelta::PixelDelta(PhysicalPosition::new(3.0, 4.0)),
            phase: TouchPhase::Moved,
        };
        let deltas = translate(&event);
        assert_eq!(deltas.len(), 1);
        match &deltas[0] {
            InputDelta::MouseScrolled { dx, dy } => {
                assert_eq!(*dx, 3.0);
                assert_eq!(*dy, 4.0);
            }
            _ => panic!("expected MouseScrolled"),
        }
    }

    #[test]
    fn translate_unrelated_event_is_empty() {
        let event = WindowEvent::CloseRequested;
        assert!(translate(&event).is_empty());
    }
}
