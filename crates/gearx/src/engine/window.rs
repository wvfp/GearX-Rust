use anyhow::Result;
use tracing::info;
use winit::event_loop::EventLoop;

/// Creates an EventLoop. Window creation is handled by `GearXEngine::run()`
/// (see `core.rs`).
pub fn create_event_loop() -> Result<EventLoop<()>> {
    let event_loop = EventLoop::new()?;
    info!(target: "gearx::window", "Event loop created");
    Ok(event_loop)
}
