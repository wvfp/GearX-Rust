use bevy_ecs::prelude::*;
use serde::{Deserialize, Serialize};

#[cfg_attr(feature = "editor", derive(bevy_reflect::Reflect))]
#[derive(Component, Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct NameComponent(pub String);
