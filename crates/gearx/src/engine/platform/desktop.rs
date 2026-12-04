//! Desktop backend (winit).
//!
//! All winit bootstrap lives here; the rest of the engine talks to
//! this module instead of calling `winit::event_loop::EventLoop` and
//! `WindowAttributes` directly.

use anyhow::{Context, Result};
use winit::dpi::PhysicalSize;
use winit::event_loop::EventLoop;
use winit::window::WindowAttributes;

/// Desktop targets are supported by the windowing backend.
pub const SUPPORTED: bool = true;

/// Create the winit event loop.
///
/// Window creation is deferred to `ApplicationHandler::can_create_surfaces`
/// so the surface exists only after the event loop resumes.
pub fn create_event_loop() -> Result<EventLoop> {
    let event_loop = EventLoop::new().context("create winit EventLoop")?;
    tracing::info!(target: "gearx::platform", "desktop event loop created");
    Ok(event_loop)
}

/// Window attributes shared by the editor and the examples.
pub fn window_attributes(title: &str, width: u32, height: u32) -> WindowAttributes {
    WindowAttributes::default()
        .with_title(title)
        .with_surface_size(PhysicalSize::new(width, height))
}
