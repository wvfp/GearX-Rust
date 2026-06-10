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

    let engine = gearx::engine::core::GearXEngine::new("GearX-Pro — Sprites", 1280, 720);

    // Populate the sprite world (CPU-only, no GPU needed).
    let mut world = spawn_world();

    // GPU state is created lazily on the first frame, after the
    // ApplicationHandler::resumed() callback creates the window & backend.
    let mut state: Option<SpriteDemoState> = None;

    engine.run(move |eng, _dt| {
        // Lazy GPU init on first frame.
        if state.is_none() {
            match SpriteDemoState::new(
                &eng.render_backend().device,
                eng.render_backend().surface_config.format,
                eng.render_backend().size,
            ) {
                Ok(s) => state = Some(s),
                Err(e) => {
                    tracing::error!(target: "sprite-demo", "GPU state init error: {}", e);
                    return;
                }
            }
        }

        let state = state.as_ref().expect("GPU state initialized");

        // Bounce the blue sprite.
        tick_sprites(&mut world, state.spawn_time);

        // Acquire a frame and render.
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
