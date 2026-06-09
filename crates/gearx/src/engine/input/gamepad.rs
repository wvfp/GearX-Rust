//! Optional gamepad polling via `gilrs`.
//!
//! Enabled by the `input-gamepad` cargo feature (off by default).
//! When disabled, `poll_gamepad` is a no-op so the engine compiles
//! and runs without any gamepad dependency.

use super::state::GamepadState;

#[cfg(feature = "input-gamepad")]
pub fn poll_gamepad(state: &mut GamepadState) {
    use gilrs::{ev::EventType, Event, Gilrs};

    // gilrs::Gilrs::new() is the entry point; if it fails (no backend,
    // headless CI, etc.) we silently leave the previous state alone.
    let mut gilrs = match Gilrs::new() {
        Ok(g) => g,
        Err(_) => return,
    };

    // Drain queued events.
    while let Some(Event { event, .. }) = gilrs.next_event() {
        match event {
            EventType::Connected => {
                state.connected = true;
                // Best-effort: read the first gamepad's name for display.
                if let Some((id, gp)) = gilrs.gamepads().next() {
                    state.name = gp.name().to_string();
                    let _ = id;
                }
            }
            EventType::Disconnected => {
                state.connected = false;
                state.pressed.clear();
                state.just_pressed.clear();
                state.just_released.clear();
            }
            EventType::ButtonPressed(b, _) => {
                if let Some(gb) = map_button(b) {
                    if !state.pressed.contains(&gb) {
                        state.pressed.push(gb);
                    }
                    if !state.just_pressed.contains(&gb) {
                        state.just_pressed.push(gb);
                    }
                }
            }
            EventType::ButtonReleased(b, _) => {
                if let Some(gb) = map_button(b) {
                    state.pressed.retain(|x| *x != gb);
                    if !state.just_released.contains(&gb) {
                        state.just_released.push(gb);
                    }
                }
            }
            EventType::AxisChanged(axis, value, _) => match axis {
                gilrs::Axis::LeftStickX => state.left_stick.0 = value,
                gilrs::Axis::LeftStickY => state.left_stick.1 = value,
                gilrs::Axis::RightStickX => state.right_stick.0 = value,
                gilrs::Axis::RightStickY => state.right_stick.1 = value,
                gilrs::Axis::LeftZ => state.left_trigger = (value + 1.0) * 0.5,
                gilrs::Axis::RightZ => state.right_trigger = (value + 1.0) * 0.5,
                _ => {}
            },
            _ => {}
        }
    }

    // Update the first connected gamepad's continuous axis values.
    if let Some((_, gp)) = gilrs.gamepads().next() {
        state.left_stick = (
            gp.value(gilrs::Axis::LeftStickX),
            gp.value(gilrs::Axis::LeftStickY),
        );
        state.right_stick = (
            gp.value(gilrs::Axis::RightStickX),
            gp.value(gilrs::Axis::RightStickY),
        );
        state.left_trigger = (gp.value(gilrs::Axis::LeftZ) + 1.0) * 0.5;
        state.right_trigger = (gp.value(gilrs::Axis::RightZ) + 1.0) * 0.5;
    }
}

#[cfg(feature = "input-gamepad")]
fn map_button(b: gilrs::ev::Button) -> Option<super::button::GamepadButton> {
    use gilrs::ev::Button as Gb;
    use super::button::GamepadButton;
    match b {
        Gb::South => Some(GamepadButton::South),
        Gb::East => Some(GamepadButton::East),
        Gb::West => Some(GamepadButton::West),
        Gb::North => Some(GamepadButton::North),
        Gb::Start => Some(GamepadButton::Start),
        Gb::Select => Some(GamepadButton::Select),
        Gb::LeftTrigger => Some(GamepadButton::L1),
        Gb::RightTrigger => Some(GamepadButton::R1),
        Gb::LeftTrigger2 => Some(GamepadButton::L2),
        Gb::RightTrigger2 => Some(GamepadButton::R2),
        Gb::LeftThumb => Some(GamepadButton::LeftStick),
        Gb::RightThumb => Some(GamepadButton::RightStick),
        Gb::DPadUp => Some(GamepadButton::DpadUp),
        Gb::DPadDown => Some(GamepadButton::DpadDown),
        Gb::DPadLeft => Some(GamepadButton::DpadLeft),
        Gb::DPadRight => Some(GamepadButton::DpadRight),
        _ => None,
    }
}

#[cfg(not(feature = "input-gamepad"))]
pub fn poll_gamepad(_state: &mut GamepadState) {}
