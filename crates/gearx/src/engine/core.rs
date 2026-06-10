use std::time::Instant;

use anyhow::Result;
use bevy_ecs::prelude::*;
use tracing::{info, debug};
use winit::dpi::PhysicalSize;
use winit::event::{ElementState, KeyEvent, WindowEvent};
use winit::event_loop::EventLoop;
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::Window;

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
    pub window: Option<Window>,
    pub event_loop: Option<EventLoop<()>>,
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
        }
    }

    pub fn initialize(&mut self) -> Result<()> {
        info!(target: "gearx::engine", "Initializing GearX-Pro Engine...");

        let (event_loop, window) = crate::engine::window::create_window(&self.title, self.width, self.height)?;
        let backend = RenderBackend::new(&window, (self.width, self.height))?;

        self.window = Some(window);
        self.event_loop = Some(event_loop);
        self.render_backend = Some(backend);
        self.state = EngineState::Running;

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
            }
        }
    }

    fn handle_resize(&mut self, new_size: PhysicalSize<u32>) {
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

        self.pending_resize = Some((new_size.width, new_size.height));
    }

    pub fn run<F>(&mut self, mut frame_callback: F) -> Result<()>
    where
        F: FnMut(&mut GearXEngine, f32),
    {
        if self.state != EngineState::Running {
            self.initialize()?;
        }

        info!(
            target: "gearx::engine",
            "Starting game loop (target: {:.0} FPS)",
            1.0 / self.target_frame_dt
        );

        let event_loop = self.event_loop.take().expect("Event loop already consumed");

        // TODO(v0.2): migrate to `EventLoop::run_app` + a struct
        // implementing `ApplicationHandler<()>` to clear the winit 0.31
        // deprecation. The current `run` closure is the only ergonomic
        // path on winit 0.30; the migration needs to move input-bridge
        // wiring, frame timing, and the user `frame_callback` into
        // trait methods, which is a focused but non-trivial refactor.
        #[allow(deprecated)]
        event_loop.run(|event, elwt| {
            use winit::event::Event;

            elwt.set_control_flow(winit::event_loop::ControlFlow::WaitUntil(
                std::time::Instant::now() + std::time::Duration::from_secs_f32(self.target_frame_dt),
            ));

            match event {
                Event::WindowEvent { event, .. } => {
                    // Feed every window event into the input bridge.
                    for delta in crate::engine::input::translate(&event) {
                        self.input_state.apply(delta);
                    }

                    match event {
                        WindowEvent::CloseRequested => {
                            info!(target: "gearx::engine", "Shutdown requested");
                            self.state = EngineState::ShuttingDown;
                            elwt.exit();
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
                            self.state = EngineState::ShuttingDown;
                            elwt.exit();
                        }

                        WindowEvent::Resized(new_size) => {
                            self.handle_resize(new_size);
                        }

                        WindowEvent::Moved(_) => {
                            debug!(target: "gearx::engine", "Window moved");
                        }

                        WindowEvent::RedrawRequested => {
                            self.apply_pending_resize();

                            if !self.minimized {
                                // Poll gamepad BEFORE begin_frame so the
                                // latest gilrs events contribute to the
                                // current frame's `just_pressed` set.
                                crate::engine::input::gamepad::poll_gamepad(
                                    &mut self.input_state.gamepad,
                                );

                                // Reset frame-edge state (just_*, mouse delta, scroll)
                                // before systems query the new frame.
                                self.input_state.begin_frame();
                                self.time.tick();
                                self.world
                                    .insert_resource(crate::engine::ecs::FrameTime(self.time.delta_time));

                                // Mirror the engine-side input state into the ECS
                                // world resource so `Res<InputState>` systems see it.
                                {
                                    let mut world_input = self
                                        .world
                                        .resource_mut::<crate::engine::input::InputState>();
                                    *world_input = self.input_state.clone();
                                }

                                self.schedule.run(&mut self.world);
                                frame_callback(self, self.time.delta_time);
                            }

                            if let Some(window) = &self.window {
                                window.request_redraw();
                            }
                        }

                        _ => {}
                    }
                }

                Event::AboutToWait => {
                    if let Some(window) = &self.window {
                        window.request_redraw();
                    }
                }

                _ => {}
            }
        })?;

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
        self.render_backend.as_ref().expect("Engine not initialized: render_backend is None. Call initialize() first.")
    }

    pub fn window(&self) -> &Window {
        self.window.as_ref().expect("Engine not initialized: window is None. Call initialize() first.")
    }
}