use anyhow::Result;
use bevy_ecs::prelude::*;
use tracing::{debug, info};
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::window::{Window, WindowAttributes, WindowId};

use crate::engine::render::RenderBackend;
use crate::engine::resource::ResourceManager;
use crate::engine::runtime::{EngineRuntime, EngineTime};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EngineState {
    Uninitialized,
    Running,
    ShuttingDown,
}

/// Backwards-compatible alias: the clock now lives in the runtime.
pub type Time = EngineTime;

pub struct GearXEngine {
    pub state: EngineState,
    pub window: Option<Box<dyn Window>>,
    pub event_loop: Option<EventLoop>,
    pub render_backend: Option<RenderBackend>,
    pub resource_manager: ResourceManager,
    /// Window-less core: world, phase schedules, clock, input, commands.
    pub runtime: EngineRuntime,
    pub title: String,
    pub width: u32,
    pub height: u32,
    pending_resize: Option<(u32, u32)>,
    minimized: bool,
    /// M2.6: engine-side mirror of [`crate::engine::error::LastEngineState`].
    /// Mirrored into the global panic-hook singleton each frame so the
    /// crash dump shows up-to-date frame / entity / last-event info.
    pub last_engine_state: crate::engine::error::LastEngineState,
}

impl GearXEngine {
    pub fn new(title: &str, width: u32, height: u32) -> Self {
        #[cfg_attr(not(feature = "agent-module"), allow(unused_mut))]
        let mut runtime = EngineRuntime::new();
        // Built-in subsystem modules decide what the runtime runs.
        // `ModuleRegistry`-driven selection lands with R5; for now the
        // compile-time feature set is the source of truth.
        #[cfg(feature = "agent-module")]
        {
            runtime.install_module(std::sync::Arc::new(crate::engine::render::Render2dModule));
            #[cfg(feature = "audio")]
            runtime.install_module(std::sync::Arc::new(crate::engine::audio::AudioModule));
            #[cfg(feature = "physics")]
            runtime.install_module(std::sync::Arc::new(crate::engine::physics::PhysicsModule));
        }

        Self {
            state: EngineState::Uninitialized,
            window: None,
            event_loop: None,
            render_backend: None,
            resource_manager: ResourceManager::new(),
            runtime,
            title: title.to_string(),
            width,
            height,
            pending_resize: None,
            minimized: false,
            last_engine_state: crate::engine::error::LastEngineState::default(),
        }
    }

    pub fn initialize(&mut self) -> Result<()> {
        if self.state != EngineState::Uninitialized {
            return Ok(());
        }

        info!(target: "gearx::engine", "Initializing GearX-Pro Engine...");

        self.event_loop = Some(crate::engine::window::create_event_loop()?);

        info!(target: "gearx::engine", "Engine initialized successfully");
        Ok(())
    }

    /// Shared world owned by the runtime.
    pub fn world(&self) -> &World {
        self.runtime.world()
    }

    pub fn world_mut(&mut self) -> &mut World {
        self.runtime.world_mut()
    }

    pub fn input(&self) -> &crate::engine::input::InputState {
        self.runtime.input()
    }

    pub fn time(&self) -> &EngineTime {
        self.runtime.time()
    }

    /// Run the runtime's render phase against an arbitrary target.
    /// R2 ships the instanced 2D pipeline + offscreen targets; wiring
    /// the editor's egui image lands with R3 (E1.4).
    pub fn render_to(&mut self, target: &wgpu::TextureView) {
        self.runtime.render_to(target);
    }

    /// Allocate an offscreen viewport target matching the swapchain
    /// format so it can be sampled by egui / post-processing.
    pub fn create_viewport_target(
        &self,
        size: (u32, u32),
    ) -> Result<crate::engine::render::ViewportTarget> {
        let backend = self
            .render_backend
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("render backend not initialized"))?;
        Ok(crate::engine::render::ViewportTarget::new(
            &backend.device,
            size,
            backend.surface_config.format,
        ))
    }

    fn apply_pending_resize(&mut self) {
        if let Some((new_w, new_h)) = self.pending_resize.take() {
            if (new_w, new_h) != (self.width, self.height) {
                self.width = new_w;
                self.height = new_h;
                if let Some(backend) = &mut self.render_backend {
                    backend.resize((new_w, new_h));
                }
                // M2.6: propagate the new aspect to every
                // `CameraComponent` so 2D orthographic cameras
                // and 3D perspective cameras can rebuild their
                // projection on the next render.
                let aspect = self.aspect_ratio();
                let mut cam_query = self
                    .runtime
                    .world_mut()
                    .query::<&mut crate::engine::ecs::CameraComponent>();
                for mut cam in cam_query.iter_mut(self.runtime.world_mut()) {
                    cam.set_aspect(aspect);
                }
            }
        }
    }

    fn handle_surface_resized(&mut self, new_size: PhysicalSize<u32>) {
        if new_size.width == 0 || new_size.height == 0 {
            if !self.minimized {
                self.minimized = true;
            }
            return;
        }

        self.minimized = false;

        if (new_size.width, new_size.height) == (self.width, self.height) {
            return;
        }

        // M2.6: tag the resize in `last_engine_state` so the panic
        // hook can name it. The actual GPU + camera work happens in
        // `apply_pending_resize` (called from `RedrawRequested`).
        self.last_engine_state.last_event =
            format!("Resized {}x{}", new_size.width, new_size.height);
        self.pending_resize = Some((new_size.width, new_size.height));
    }

    /// Run the event loop using the `ApplicationHandler` trait (winit 0.31).
    ///
    /// `frame_callback` is called every frame with `(&mut GearXEngine, dt)`
    /// after the runtime ran its frame phases. ESC is no longer a quit
    /// shortcut — closing the window is the frontend-level policy.
    pub fn run<F>(mut self, frame_callback: F) -> Result<()>
    where
        F: FnMut(&mut GearXEngine, f32) + 'static,
    {
        if self.event_loop.is_none() {
            self.initialize()?;
        }

        info!(target: "gearx::engine", "Starting game loop");

        let event_loop = self.event_loop.take().expect("Event loop already consumed");

        let app = DesktopApp {
            engine: self,
            frame_callback,
        };

        event_loop
            .run_app(app)
            .map_err(|e| anyhow::anyhow!("Event loop error: {:?}", e))?;

        Ok(())
    }

    pub fn aspect_ratio(&self) -> f32 {
        if self.height == 0 {
            1.0
        } else {
            self.width as f32 / self.height as f32
        }
    }

    pub fn render_backend(&self) -> &RenderBackend {
        self.render_backend
            .as_ref()
            .expect("Engine not initialized: render_backend is None. Call initialize() first.")
    }

    pub fn render_backend_mut(&mut self) -> &mut RenderBackend {
        self.render_backend
            .as_mut()
            .expect("Engine not initialized: render_backend is None. Call initialize() first.")
    }

    pub fn window(&self) -> &dyn Window {
        self.window
            .as_deref()
            .expect("Engine not initialized: window is None. Call initialize() first.")
    }

    /// M2.6: flip the fullscreen flag on the render backend. v0.1 is
    /// a stub — see [`RenderBackend::toggle_fullscreen`] for the
    /// upgrade note. Safe to call before `initialize()`: the
    /// no-op-with-warning path triggers when the backend is absent.
    pub fn toggle_fullscreen(&mut self) {
        if let Some(backend) = self.render_backend.as_mut() {
            backend.toggle_fullscreen();
        } else {
            tracing::warn!(
                target: "gearx::engine",
                "toggle_fullscreen() called before render backend is ready; no-op"
            );
        }
        self.last_engine_state.last_event = format!(
            "FullscreenToggle -> {}",
            self.render_backend
                .as_ref()
                .map(|b| b.fullscreen)
                .unwrap_or(false)
        );
    }

    /// Push the current `last_engine_state` mirror into the global
    /// panic-hook singleton so a crash anywhere in the engine reports
    /// the most recent frame / entity / last-event info. Called once
    /// per `RedrawRequested` cycle.
    pub fn sync_last_engine_state(&mut self) {
        let time = self.runtime.time();
        self.last_engine_state.frame = time.frame_count;
        self.last_engine_state.fps = time.fps;
        self.last_engine_state.entity_count =
            crate::engine::scene::count_user_entities(self.runtime.world()) as u32;

        let mirror = self.last_engine_state.clone();
        let mut global = crate::engine::error::last_state();
        *global = mirror;
    }
}

// ---------------------------------------------------------------------------
// DesktopApp — the winit frontend for EngineRuntime
// ---------------------------------------------------------------------------

/// `DesktopApp` owns the window, GPU backend and event loop, translates
/// winit events into the runtime's input state, and drives one runtime
/// frame per redraw. All engine logic lives in [`EngineRuntime`].
struct DesktopApp<F: FnMut(&mut GearXEngine, f32)> {
    engine: GearXEngine,
    frame_callback: F,
}

impl<F: FnMut(&mut GearXEngine, f32)> ApplicationHandler for DesktopApp<F> {
    fn can_create_surfaces(&mut self, event_loop: &dyn ActiveEventLoop) {
        info!(target: "gearx::engine", "can_create_surfaces — creating window & GPU backend");

        let window_attrs = WindowAttributes::default()
            .with_title(&self.engine.title)
            .with_surface_size(PhysicalSize::new(self.engine.width, self.engine.height));
        let window = event_loop
            .create_window(window_attrs)
            .expect("Failed to create window");

        let backend = RenderBackend::new(window.as_ref(), (self.engine.width, self.engine.height))
            .expect("Failed to initialize render backend");

        self.engine.window = Some(window);
        self.engine.render_backend = Some(backend);
        self.engine.state = EngineState::Running;

        info!(target: "gearx::engine", "Window & GPU backend ready");
    }

    fn window_event(
        &mut self,
        event_loop: &dyn ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        // Feed every window event straight into the runtime's ECS
        // `InputState` resource — no per-frame clone.
        for delta in crate::engine::input::translate(&event) {
            self.engine.runtime.input_mut().apply(delta);
        }

        match event {
            WindowEvent::CloseRequested => {
                info!(target: "gearx::engine", "Shutdown requested");
                self.engine.state = EngineState::ShuttingDown;
                event_loop.exit();
            }

            WindowEvent::SurfaceResized(new_size) => {
                self.engine.handle_surface_resized(new_size);
            }

            WindowEvent::Moved(_) => {
                debug!(target: "gearx::engine", "Window moved");
            }

            WindowEvent::RedrawRequested => {
                self.engine.apply_pending_resize();

                if !self.engine.minimized {
                    // Poll gamepad BEFORE the frame so the latest
                    // gilrs events contribute to this frame.
                    crate::engine::input::gamepad::poll_gamepad(
                        &mut self.engine.runtime.input_mut().gamepad,
                    );

                    self.engine.runtime.tick();

                    let dt = self.engine.runtime.time().delta_time;
                    (self.frame_callback)(&mut self.engine, dt);

                    // M2.6: mirror engine state into the global
                    // panic-hook singleton so a crash reports the
                    // most recent frame / entity / last-event info.
                    self.engine.sync_last_engine_state();
                }

                if let Some(window) = &self.engine.window {
                    window.request_redraw();
                }
            }

            _ => {}
        }
    }

    fn about_to_wait(&mut self, _event_loop: &dyn ActiveEventLoop) {
        if let Some(window) = &self.engine.window {
            window.request_redraw();
        }
    }
}
