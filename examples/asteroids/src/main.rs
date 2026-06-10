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
use asteroids::render::{render_frame, AsteroidRenderState};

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

    let engine = gearx::engine::core::GearXEngine::new("GearX-Pro — Asteroids", 1280, 720);

    // CPU-only setup — no GPU backend needed (world + schedule).
    use asteroids::world::{asteroid_schedule, spawn_initial_world, DEFAULT_SEED};
    let (mut asteroid_world, _entities) = spawn_initial_world(DEFAULT_SEED);
    let mut asteroid_sched = asteroid_schedule();
    let world_count_at_init = asteroid_world.iter_entities().count();
    println!("[asteroids] spawned {} entities", world_count_at_init);

    // GPU state is created lazily on the first frame, after the
    // ApplicationHandler::resumed() callback creates the window & backend.
    let mut render_state: Option<AsteroidRenderState> = None;

    engine.run(move |eng, dt| {
        // Lazy GPU init on first frame.
        if render_state.is_none() {
            use asteroids::assets::build_assets;
            use gearx::engine::camera::PerspectiveCamera;
            use gearx::engine::math;

            let backend = eng.render_backend();
            let shader_src = match std::fs::read_to_string("shaders/triangle.wgsl") {
                Ok(s) => s,
                Err(e) => {
                    tracing::error!(target: "asteroids", "failed to read shader: {}", e);
                    return;
                }
            };
            match build_assets(
                &backend.device,
                &backend.queue,
                backend.surface_config.format,
                backend.size,
                &shader_src,
            ) {
                Ok(assets) => {
                    let camera = PerspectiveCamera::new(
                        math::Vec3::new(0.0, 0.0, 14.0),
                        math::Vec3::ZERO,
                        eng.aspect_ratio(),
                    );
                    render_state = Some(AsteroidRenderState { assets, camera });
                }
                Err(e) => {
                    tracing::error!(target: "asteroids", "GPU asset build error: {}", e);
                    return;
                }
            }
        }

        let state = render_state.as_mut().expect("render state initialized");
        asteroid_sched.run(&mut asteroid_world);
        if let Err(e) = render_frame(eng, state, &mut asteroid_world, dt) {
            tracing::error!(target: "asteroids", "render error: {}", e);
        }
    })?;

    Ok(())
}
