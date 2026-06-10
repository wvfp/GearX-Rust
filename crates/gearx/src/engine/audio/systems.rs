//! Audio systems. v0.1 has only one: insert `AudioManager` if absent.

use bevy_ecs::prelude::*;

use crate::engine::audio::manager::AudioManager;

/// Insert `AudioManager` as a resource if missing. Idempotent.
/// Call once before any other audio system (or any system that
/// `Res<AudioManager>`s).
pub fn audio_init_world(mut commands: Commands) {
    commands.init_resource::<AudioManager>();
}
