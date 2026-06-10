use bevy_ecs::prelude::*;
use glam::Vec3;
use serde::{Deserialize, Serialize};

#[derive(Component, Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct VelocityComponent(pub Vec3);
