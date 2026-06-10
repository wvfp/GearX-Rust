//! Per-frame systems for the Asteroids demo.

use bevy_ecs::prelude::*;
use gearx::engine::ecs::{TransformComponent, VelocityComponent};
use gearx::engine::input::{Button, InputState};
use winit::keyboard::KeyCode;

/// Marker component for the player entity. Set by `spawn_player`.
#[derive(Component)]
pub struct PlayerTag;

/// Push the player by reading W/A/S/D/Arrows from the engine's `InputState`.
///
/// The `InputState` is mirrored into the ECS world resource by the engine's
/// `initialize()`; system reads it via `Res<InputState>`.
#[allow(dead_code)] // v0.2 will wire this into the asteroids schedule.
pub fn player_input_system(
    input: Res<InputState>,
    mut query: Query<&mut VelocityComponent, With<PlayerTag>>,
) {
    let mut dir = glam::Vec2::ZERO;
    if input.pressed(Button::Key(KeyCode::KeyW)) || input.pressed(Button::Key(KeyCode::ArrowUp)) {
        dir.y += 1.0;
    }
    if input.pressed(Button::Key(KeyCode::KeyS)) || input.pressed(Button::Key(KeyCode::ArrowDown)) {
        dir.y -= 1.0;
    }
    if input.pressed(Button::Key(KeyCode::KeyA)) || input.pressed(Button::Key(KeyCode::ArrowLeft)) {
        dir.x -= 1.0;
    }
    if input.pressed(Button::Key(KeyCode::KeyD))
        || input.pressed(Button::Key(KeyCode::ArrowRight))
    {
        dir.x += 1.0;
    }
    if dir.length_squared() > 0.0 {
        dir = dir.normalize();
    }
    let thrust = glam::Vec3::new(dir.x, dir.y, 0.0) * 6.0;

    for mut vel in query.iter_mut() {
        vel.0 += thrust * 0.016; // approx one frame at 60 Hz
    }
}

/// Asteroid spin: rotate the `TransformComponent` around its current axis.
pub fn asteroid_spin_system(mut query: Query<&mut TransformComponent>) {
    for mut t in query.iter_mut() {
        // v0.1: uniform 0.5 rad/sec; per-asteroid spin rate would need a
        // `SpinRate` component (v0.2).
        let dt = 1.0 / 60.0;
        let q = glam::Quat::from_rotation_z(dt * 0.5);
        t.rotation = q * t.rotation;
    }
}

/// Wrap any entity whose translation is outside the play area back inside.
pub fn wrap_around_system(mut query: Query<&mut TransformComponent>) {
    use super::world::HALF_EXTENT;
    for mut t in query.iter_mut() {
        if t.translation.x > HALF_EXTENT {
            t.translation.x = -HALF_EXTENT;
        } else if t.translation.x < -HALF_EXTENT {
            t.translation.x = HALF_EXTENT;
        }
        if t.translation.y > HALF_EXTENT {
            t.translation.y = -HALF_EXTENT;
        } else if t.translation.y < -HALF_EXTENT {
            t.translation.y = HALF_EXTENT;
        }
    }
}
