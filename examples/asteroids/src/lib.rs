//! Asteroids demo: world construction, systems, GPU assets, and rendering.
//!
//! The world-construction and system logic (`world.rs`, `systems.rs`) is
//! pure CPU and tested by `crates/gearx/tests/asteroids_e2e.rs`. The
//! GPU layer (`assets.rs`, `render.rs`) is only used by the demo binary
//! itself (`bin "asteroids"` in this crate).
//!
//! The ECS world is owned by `main.rs` and passed into [`render::render_frame`]
//! each frame; we deliberately keep it separate from `engine.world`
//! because bevy_ecs 0.15 has no first-class cross-world entity transfer.

pub mod assets;
pub mod render;
pub mod systems;
pub mod world;
