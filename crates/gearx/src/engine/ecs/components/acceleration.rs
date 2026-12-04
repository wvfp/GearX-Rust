use bevy_ecs::prelude::*;
use glam::Vec3;
use serde::{Deserialize, Serialize};

#[cfg_attr(feature = "editor", derive(bevy_reflect::Reflect))]
#[derive(Component, Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AccelerationComponent(#[cfg_attr(feature = "editor", reflect(ignore))] pub Vec3);
