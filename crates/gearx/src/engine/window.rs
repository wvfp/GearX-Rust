use anyhow::Result;
use tracing::info;
use winit::dpi::PhysicalSize;
use winit::event_loop::EventLoop;
use winit::window::Window;

pub fn create_window(title: &str, width: u32, height: u32) -> Result<(EventLoop<()>, Window)> {
    let event_loop = EventLoop::new()?;
    // TODO(v0.2): `EventLoop::create_window` is deprecated in winit 0.31
    // in favor of `ActiveEventLoop::create_window` (called from the
    // `ApplicationHandler::resumed` callback). Tracked alongside the
    // `EventLoop::run` → `run_app` migration in `core.rs`.
    #[allow(deprecated)]
    let window = event_loop.create_window(
        Window::default_attributes()
            .with_title(title)
            .with_inner_size(PhysicalSize::new(width, height)),
    )?;

    info!(target: "gearx::window", "Window created: {} ({}x{})", title, width, height);
    Ok((event_loop, window))
}