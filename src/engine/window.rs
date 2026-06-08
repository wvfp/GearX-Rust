use anyhow::Result;
use tracing::info;
use winit::dpi::PhysicalSize;
use winit::event_loop::EventLoop;
use winit::window::Window;

pub fn create_window(title: &str, width: u32, height: u32) -> Result<(EventLoop<()>, Window)> {
    let event_loop = EventLoop::new()?;
    let window = event_loop.create_window(
        Window::default_attributes()
            .with_title(title)
            .with_inner_size(PhysicalSize::new(width, height)),
    )?;

    info!(target: "gearx::window", "Window created: {} ({}x{})", title, width, height);
    Ok((event_loop, window))
}