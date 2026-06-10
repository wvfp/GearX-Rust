//! Asteroids demo binary entry point.
//!
//! Spins up a `GearXEngine` for the winit / wgpu event loop, builds a
//! separate `bevy_ecs::World` containing the player + 24 asteroids,
//! ticks the asteroids schedule every frame, and renders each entity
//! with a shared triangle mesh.
//!
//! Run with:  `cargo run -p asteroids-demo`
//!   (must be invoked from the workspace root, where `shaders/` and
//!   `assets/textures/` are reachable via relative paths).

use anyhow::Result;
use asteroids::render::{render_frame, setup_demo, AsteroidRenderState};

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

    let mut engine = gearx::engine::core::GearXEngine::new("GearX-Pro — Asteroids", 1280, 720);
    engine.initialize()?;

    let (mut world, mut schedule, mut state): (
        bevy_ecs::world::World,
        bevy_ecs::schedule::Schedule,
        AsteroidRenderState,
    ) = setup_demo(&mut engine)?;
    let world_count_at_init = world.iter_entities().count();
    println!("[asteroids] spawned {} entities", world_count_at_init);

    engine.run(|eng, dt| {
        // Tick the asteroids world (acceleration → velocity → AABB →
        // wrap → spin → lifetime).
        schedule.run(&mut world);
        // Render every entity with a TransformComponent.
        if let Err(e) = render_frame(eng, &mut state, &mut world, dt) {
            tracing::error!(target: "asteroids", "render error: {}", e);
        }
    })?;

    Ok(())
}
