//! Backwards-compatible desktop event-loop helper.
//!
//! New code should call [`crate::engine::platform::desktop`] directly;
//! this wrapper stays for existing examples and the legacy engine.

use anyhow::Result;
use winit::event_loop::EventLoop;

/// Creates a desktop event loop via [`crate::engine::platform::desktop`].
pub fn create_event_loop() -> Result<EventLoop> {
    crate::engine::platform::desktop::create_event_loop()
}
