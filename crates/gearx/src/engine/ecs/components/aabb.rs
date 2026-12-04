use bevy_ecs::prelude::*;
use glam::Vec3;
use serde::{Deserialize, Serialize};

#[cfg_attr(feature = "editor", derive(bevy_reflect::Reflect))]
#[derive(Component, Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AabbComponent {
    #[cfg_attr(feature = "editor", reflect(ignore))]
    pub min: Vec3,
    #[cfg_attr(feature = "editor", reflect(ignore))]
    pub max: Vec3,
}
