//! Animated sprite demo binary entry point.
//!
//! CPU-only: walks a 4-frame loop for 16 ticks, printing the
//! current frame each step. The actual GPU path is in
//! `sprite-demo`; this demo only validates the ECS ↔ animation
//! system wiring on the CPU side.
//!
//! Run with: `cargo run -p animated-sprite`

use animated_sprite::{spawn_world, tick};

fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::builder()
                .with_default_directive(tracing_subscriber::filter::LevelFilter::INFO.into())
                .from_env_lossy(),
        )
        .with_target(false)
        .init();

    let mut world = spawn_world();
    let dt = 0.125_f32; // 8 fps → 1 frame per tick
    for tick_idx in 0..16 {
        let frame = tick(&mut world, dt);
        println!("tick {tick_idx:2}: frame={frame}");
    }
    Ok(())
}
