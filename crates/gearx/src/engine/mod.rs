pub mod assets;
pub mod core;
pub mod input;
pub mod window;
pub mod math;
pub mod ecs;
pub mod scene;
pub mod camera;
pub mod resource;
pub mod render;
pub mod physics;
pub mod audio;
pub mod content;
pub mod ui;
pub mod config;
pub mod error;

#[cfg(feature = "agent-module")]
pub mod kernel;
#[cfg(feature = "agent-module")]
pub mod modules;

#[cfg(feature = "agent-dev")]
pub mod agent;

#[cfg(feature = "editor")]
pub mod editor;

pub use core::GearXEngine;
pub use math::*;
pub use ecs::*;
pub use camera::*;
pub use resource::ResourceManager;
pub use render::*;