use bevy_ecs::prelude::Resource;

use super::axis::Axis;
use super::button::{Button, GamepadButton, MouseButton};
use winit::keyboard::KeyCode;

#[derive(Debug, Default, Clone)]
pub struct KeyboardState {
    pub(crate) pressed: Vec<KeyCode>,
    pub(crate) just_pressed: Vec<KeyCode>,
    pub(crate) just_released: Vec<KeyCode>,
}

#[derive(Debug, Default, Clone)]
pub struct MouseState {
    pub position: (f32, f32),
    pub delta: (f32, f32),
    pub(crate) pressed: Vec<MouseButton>,
    pub(crate) just_pressed: Vec<MouseButton>,
    pub(crate) just_released: Vec<MouseButton>,
    pub scroll: (f32, f32),
}

#[derive(Debug, Default, Clone)]
pub struct GamepadState {
    pub connected: bool,
    pub name: String,
    pub left_stick: (f32, f32),
    pub right_stick: (f32, f32),
    pub left_trigger: f32,
    pub right_trigger: f32,
    pub(crate) pressed: Vec<GamepadButton>,
    pub(crate) just_pressed: Vec<GamepadButton>,
    pub(crate) just_released: Vec<GamepadButton>,
}

#[derive(Debug, Default, Resource, Clone)]
pub struct InputState {
    pub keyboard: KeyboardState,
    pub mouse: MouseState,
    pub gamepad: GamepadState,
}

impl InputState {
    pub fn pressed(&self, button: Button) -> bool {
        match button {
            Button::Key(k) => self.keyboard.pressed.contains(&k),
            Button::Mouse(m) => self.mouse.pressed.contains(&m),
            Button::Gamepad(g) => self.gamepad.pressed.contains(&g),
        }
    }

    pub fn just_pressed(&self, button: Button) -> bool {
        match button {
            Button::Key(k) => self.keyboard.just_pressed.contains(&k),
            Button::Mouse(m) => self.mouse.just_pressed.contains(&m),
            Button::Gamepad(g) => self.gamepad.just_pressed.contains(&g),
        }
    }

    pub fn just_released(&self, button: Button) -> bool {
        match button {
            Button::Key(k) => self.keyboard.just_released.contains(&k),
            Button::Mouse(m) => self.mouse.just_released.contains(&m),
            Button::Gamepad(g) => self.gamepad.just_released.contains(&g),
        }
    }

    pub fn axis(&self, axis: Axis) -> f32 {
        match axis {
            Axis::MouseX => self.mouse.position.0,
            Axis::MouseY => self.mouse.position.1,
            Axis::MouseDeltaX => self.mouse.delta.0,
            Axis::MouseDeltaY => self.mouse.delta.1,
            Axis::ScrollX => self.mouse.scroll.0,
            Axis::ScrollY => self.mouse.scroll.1,
            Axis::GamepadLeftStickX => self.gamepad.left_stick.0,
            Axis::GamepadLeftStickY => self.gamepad.left_stick.1,
            Axis::GamepadRightStickX => self.gamepad.right_stick.0,
            Axis::GamepadRightStickY => self.gamepad.right_stick.1,
            Axis::GamepadLeftTrigger => self.gamepad.left_trigger,
            Axis::GamepadRightTrigger => self.gamepad.right_trigger,
        }
    }
}
