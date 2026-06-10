//! 2D sprite demo binary entry point.
//!
//! Spins up a `GearXEngine` for the winit / wgpu event loop, builds
//! a separate `bevy_ecs::World` with two solid-colour sprites, and
//! bounces the blue one while keeping the red one fixed.
//!
//! Run with:  `cargo run -p sprite-demo`
//!   (must be invoked from the workspace root, where `shaders/` is
//!   reachable as a relative path at compile time.)

use anyhow::Result;
use sprite_demo::demo::{spawn_world, tick_sprites, SpriteDemoState};

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::builder()
                .with_default_directive(tracing_subscriber::filter::LevelFilter::INFO.into())
                .from_env_lossy()
                .add_directive(
                    "wgpu_hal=OFF"
                        .parse()
                        .expect("valid filter directive"),
                ),
        )
        .with_target(true)
        .init();

    let mut engine = gearx::engine::core::GearXEngine::new("GearX-Pro — Sprites", 1280, 720);
    engine.initialize()?;

    // 1. Build the GPU state using the engine's surface format.
    let state: SpriteDemoState = {
        let backend = engine.render_backend();
        SpriteDemoState::new(&backend.device, backend.surface_config.format, backend.size)?
    };

    // 2. Populate the sprite world.
    let mut world = spawn_world();

    // 3. Drive the engine.
    engine.run(|eng, _dt| {
        // Bounce the blue sprite.
        tick_sprites(&mut world, state.spawn_time);

        // Acquire a frame and render. `begin_frame` only needs
        // `&RenderBackend` (it borrows the surface), and so does
        // `end_frame`, so a single immutable `render_backend()`
        // call covers both. The intermediate `state.render_frame`
        // borrows the world and a fresh encoder; once `end_frame`
        // consumes them, the `&RenderBackend` borrow is released
        // at the end of the match arm.
        match eng.render_backend().begin_frame() {
            Ok((surface, mut encoder, view)) => {
                state.render_frame(
                    &mut world,
                    &view,
                    &mut encoder,
                    &eng.render_backend().queue,
                );
                eng.render_backend().end_frame(surface, encoder);
            }
            Err(e) => {
                tracing::warn!(target: "sprite-demo", "skip frame: {}", e);
            }
        }
    })?;

    Ok(())
}
