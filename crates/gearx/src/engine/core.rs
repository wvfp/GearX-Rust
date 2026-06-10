use std::time::Instant;

use anyhow::Result;
use bevy_ecs::prelude::*;
use tracing::{info, debug};
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::{ElementState, KeyEvent, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowAttributes, WindowId};

use crate::engine::render::RenderBackend;
use crate::engine::resource::ResourceManager;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EngineState {
    Uninitialized,
    Running,
    ShuttingDown,
}

pub struct Time {
    pub delta_time: f32,
    pub elapsed_time: f32,
    pub frame_count: u64,
    pub fps: f32,
    frame_start: Instant,
    fps_timer: Instant,
    fps_frame_count: u64,
}

impl Time {
    fn new() -> Self {
        let now = Instant::now();
        Self {
            delta_time: 0.0,
            elapsed_time: 0.0,
            frame_count: 0,
            fps: 0.0,
            frame_start: now,
            fps_timer: now,
            fps_frame_count: 0,
        }
    }

    fn tick(&mut self) {
        let now = Instant::now();
        self.delta_time = now.duration_since(self.frame_start).as_secs_f32();
        self.frame_start = now;
        self.elapsed_time += self.delta_time;
        self.frame_count += 1;
        self.fps_frame_count += 1;

        if now.duration_since(self.fps_timer) >= std::time::Duration::from_secs(1) {
            self.fps = self.fps_frame_count as f32;
            self.fps_frame_count = 0;
            self.fps_timer = now;
        }
    }
}

pub struct GearXEngine {
    pub state: EngineState,
    pub window: Option<Box<dyn Window>>,
    pub event_loop: Option<EventLoop>,
    pub render_backend: Option<RenderBackend>,
    pub resource_manager: ResourceManager,
    pub input_state: crate::engine::input::InputState,
    pub time: Time,
    pub world: World,
    pub schedule: Schedule,
    pub title: String,
    pub width: u32,
    pub height: u32,
    target_frame_dt: f32,
    pending_resize: Option<(u32, u32)>,
    minimized: bool,
    /// M2.6: engine-side mirror of [`crate::engine::error::LastEngineState`].
    /// Mirrored into the global panic-hook singleton each frame so the
    /// crash dump shows up-to-date frame / entity / last-event info.
    pub last_engine_state: crate::engine::error::LastEngineState,
}

impl GearXEngine {
    pub fn new(title: &str, width: u32, height: u32) -> Self {
        Self {
            state: EngineState::Uninitialized,
            window: None,
            event_loop: None,
            render_backend: None,
            resource_manager: ResourceManager::new(),
            input_state: crate::engine::input::InputState::default(),
            time: Time::new(),
            world: World::new(),
            schedule: Schedule::default(),
            title: title.to_string(),
            width,
            height,
            target_frame_dt: 1.0 / 60.0,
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

        // Register the input state as a global ECS resource. Systems can
        // query `Res<InputState>` to read keyboard / mouse / gamepad state.
        self.world.insert_resource(crate::engine::input::InputState::default());

        info!(target: "gearx::engine", "Engine initialized successfully");
        Ok(())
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
                    .world
                    .query::<&mut crate::engine::ecs::CameraComponent>();
                for mut cam in cam_query.iter_mut(&mut self.world) {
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
    /// `frame_callback` is called every frame with `(&mut GearXEngine, dt)`.
    /// The window and GPU backend are created lazily in the `resumed()` callback.
    pub fn run<F>(mut self, frame_callback: F) -> Result<()>
    where
        F: FnMut(&mut GearXEngine, f32) + 'static,
    {
        if self.event_loop.is_none() {
            self.initialize()?;
        }

        info!(
            target: "gearx::engine",
            "Starting game loop (target: {:.0} FPS)",
            1.0 / self.target_frame_dt
        );

        let event_loop = self.event_loop.take().expect("Event loop already consumed");

        let app = GearXApp {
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
        // Refreshing the frame + entity counters happens at the call
        // site (the redraw branch) so the snapshot is the freshest
        // possible at panic time.
        self.last_engine_state.frame = self.time.frame_count;
        self.last_engine_state.fps = self.time.fps;
        self.last_engine_state.entity_count =
            crate::engine::scene::count_user_entities(&self.world) as u32;

        let mirror = self.last_engine_state.clone();
        let mut global = crate::engine::error::last_state();
        *global = mirror;
    }
}

// ---------------------------------------------------------------------------
// ApplicationHandler wrapper — bridges winit 0.31 event loop to GearXEngine
// ---------------------------------------------------------------------------

/// `GearXApp` wraps a `GearXEngine` and a frame callback, implementing
/// `ApplicationHandler` so it can be passed to `EventLoop::run_app()`.
///
/// Window and GPU backend creation are deferred to `resumed()`, which is
/// the winit 0.31 idiom.
struct GearXApp<F: FnMut(&mut GearXEngine, f32)> {
    engine: GearXEngine,
    frame_callback: F,
}

impl<F: FnMut(&mut GearXEngine, f32)> ApplicationHandler for GearXApp<F> {
    fn can_create_surfaces(&mut self, event_loop: &dyn ActiveEventLoop) {
        info!(target: "gearx::engine", "can_create_surfaces — creating window & GPU backend");

        let window_attrs = WindowAttributes::default()
            .with_title(&self.engine.title)
            .with_surface_size(PhysicalSize::new(self.engine.width, self.engine.height));
        let window = event_loop
            .create_window(window_attrs)
            .expect("Failed to create window");

        let backend =
            RenderBackend::new(window.as_ref(), (self.engine.width, self.engine.height))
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
        // Feed every window event into the input bridge.
        for delta in crate::engine::input::translate(&event) {
            self.engine.input_state.apply(delta);
        }

        match event {
            WindowEvent::CloseRequested => {
                info!(target: "gearx::engine", "Shutdown requested");
                self.engine.state = EngineState::ShuttingDown;
                event_loop.exit();
            }

            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        physical_key: PhysicalKey::Code(KeyCode::Escape),
                        state: ElementState::Pressed,
                        ..
                    },
                ..
            } => {
                info!(target: "gearx::engine", "ESC pressed, shutting down");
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
                    // Poll gamepad BEFORE begin_frame so the
                    // latest gilrs events contribute to the
                    // current frame's `just_pressed` set.
                    crate::engine::input::gamepad::poll_gamepad(
                        &mut self.engine.input_state.gamepad,
                    );

                    // Reset frame-edge state (just_*, mouse delta, scroll)
                    // before systems query the new frame.
                    self.engine.input_state.begin_frame();
                    self.engine.time.tick();
                    self.engine
                        .world
                        .insert_resource(crate::engine::ecs::FrameTime(self.engine.time.delta_time));

                    // Mirror the engine-side input state into the ECS
                    // world resource so `Res<InputState>` systems see it.
                    {
                        let mut world_input = self
                            .engine
                            .world
                            .resource_mut::<crate::engine::input::InputState>();
                        *world_input = self.engine.input_state.clone();
                    }

                    self.engine.schedule.run(&mut self.engine.world);
                    let dt = self.engine.time.delta_time;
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
