//! 2D sprite demo library crate.
//!
//! Public surface is the `demo` module, which exposes:
//! - [`demo::spawn_world`]     — populate a `bevy_ecs::World` with sprites
//! - [`demo::SpriteDemoState`] — GPU pipeline + camera + clear colour
//! - [`demo::render_frame`]    — draw a single frame

pub mod demo;
