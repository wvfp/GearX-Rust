pub mod assets;
pub mod audio;
pub mod camera;
pub mod config;
pub mod content;
pub mod core;
pub mod ecs;
pub mod error;
pub mod input;
pub mod math;
pub mod physics;
pub mod render;
pub mod resource;
pub mod runtime;
pub mod scene;
pub mod ui;
pub mod window;

#[cfg(feature = "agent-module")]
pub mod kernel;
#[cfg(feature = "agent-module")]
pub mod modules;

#[cfg(feature = "agent-dev")]
pub mod agent;

#[cfg(feature = "editor")]
pub mod editor;

pub use camera::*;
pub use core::GearXEngine;
pub use ecs::*;
pub use math::*;
pub use render::*;
pub use resource::ResourceManager;
