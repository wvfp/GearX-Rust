//! Asteroids demo world, systems, GPU assets, and render path.
//!
//! The world-construction and system logic (`world.rs`, `systems.rs`) is
//! pure CPU and tested by `tests/asteroids_e2e.rs`. The GPU layer
//! (`assets.rs`, `render.rs`) is only used by the demo binary.

mod assets;
mod render;
mod systems;
mod world;

pub use assets::{build_assets, AsteroidAssets, AsteroidUniform, AsteroidVertex};
pub use render::{render_frame, setup_demo, AsteroidRenderState};
pub use systems::{asteroid_spin_system, player_input_system, wrap_around_system, PlayerTag};
pub use world::{
    asteroid_schedule, spawn_initial_world, AsteroidSpec, DEFAULT_SEED, HALF_EXTENT,
    NUM_ASTEROIDS, PLAYER_NAME,
};
