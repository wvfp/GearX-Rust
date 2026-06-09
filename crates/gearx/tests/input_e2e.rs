//! End-to-end test of the engine-level input API.
//!
//! This test does NOT open a window. It directly drives `InputState`
//! via the public `apply` / `begin_frame` methods, and then verifies
//! that query APIs work in a Bevy ECS World (the same path real
//! systems use).

use bevy_ecs::prelude::*;
use gearx::engine::input::{Axis, Button, InputDelta, InputState};
use winit::keyboard::KeyCode;

#[test]
fn keyboard_walk_pattern() {
    let mut world = World::new();
    world.insert_resource(InputState::default());

    // Frame 1: tap W then release
    {
        let mut input = world.resource_mut::<InputState>();
        input.apply(InputDelta::KeyPressed(KeyCode::KeyW));
    }
    {
        let input = world.resource::<InputState>();
        assert!(input.pressed(Button::Key(KeyCode::KeyW)));
        assert!(input.just_pressed(Button::Key(KeyCode::KeyW)));
    }

    {
        let mut input = world.resource_mut::<InputState>();
        input.begin_frame();
    }
    {
        let input = world.resource::<InputState>();
        // still held, but no longer "just"
        assert!(input.pressed(Button::Key(KeyCode::KeyW)));
        assert!(!input.just_pressed(Button::Key(KeyCode::KeyW)));
    }

    // Frame 2: release W
    {
        let mut input = world.resource_mut::<InputState>();
        input.apply(InputDelta::KeyReleased(KeyCode::KeyW));
    }
    {
        let input = world.resource::<InputState>();
        assert!(!input.pressed(Button::Key(KeyCode::KeyW)));
        assert!(input.just_released(Button::Key(KeyCode::KeyW)));
    }
}
