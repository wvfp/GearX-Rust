use bevy_ecs::prelude::*;
use glam::Vec3;
use serde::{Deserialize, Serialize};

#[derive(Component, Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AabbComponent {
    pub min: Vec3,
    pub max: Vec3,
}
