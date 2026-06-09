#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Axis {
    MouseX,
    MouseY,
    MouseDeltaX,
    MouseDeltaY,
    ScrollX,
    ScrollY,
    GamepadLeftStickX,
    GamepadLeftStickY,
    GamepadRightStickX,
    GamepadRightStickY,
    GamepadLeftTrigger,
    GamepadRightTrigger,
}
