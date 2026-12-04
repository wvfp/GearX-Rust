use bevy_ecs::prelude::*;
use serde::{Deserialize, Serialize};

#[cfg_attr(feature = "editor", derive(bevy_reflect::Reflect))]
#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LifetimeComponent {
    pub remaining: f32,
    pub total: f32,
}

impl Default for LifetimeComponent {
    fn default() -> Self {
        Self {
            remaining: 0.0,
            total: 0.0,
        }
    }
}
