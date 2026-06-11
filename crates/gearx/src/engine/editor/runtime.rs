//! E1.2 minimal editor runtime — winit + egui-wgpu event loop.
//!
//! Owns the [`EditorApp`] state machine and a winit/egui event loop.
//! F5 toggles between `Editor` and `Playing`. Esc requests quit.
//!
//! v0.1: minimal chrome — top bar (mode + scene + FPS), central
//! viewport placeholder, bottom status line. E1.3+ replaces the
//! central placeholder with the 5-panel `egui_dock` layout.

use anyhow::{Context, Result};
use raw_window_handle::{HasDisplayHandle, HasWindowHandle};
use std::time::Instant;
use tracing::{info, warn};

use winit::dpi::PhysicalSize;
use winit::event::{ElementState, Event, KeyEvent, WindowEvent};
use winit::event_loop::EventLoop;
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::Window;

use egui::{
    Color32, Context as EguiContext, FullOutput, Ui,
};

use egui_winit::State as EguiWinitState;

use super::app::EditorApp;
use super::mode::EditorMode;

/// Top-level entry point. Builds an `EventLoop`, window, wgpu + egui
/// state, and drives them through a winit 0.30 closure-based loop.
#[allow(deprecated)]
pub fn run_editor(app: EditorApp, play_scene: Option<String>) -> Result<()> {
    info!(target: "gearx::editor", "booting editor runtime");
    let event_loop = EventLoop::new().context("create winit EventLoop")?;

    // Build window eagerly (winit 0.30 style).
    let window_attrs = Window::default_attributes()
        .with_title("GearX Editor")
        .with_inner_size(PhysicalSize::new(1280, 720));
    let window = event_loop
        .create_window(window_attrs)
        .context("create editor window")?;

    // Initialize wgpu backend.
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());

    let raw_handle = window.window_handle()
        .map_err(|e| anyhow::anyhow!("window_handle: {e}"))?;
    let display_handle = window.display_handle()
        .map_err(|e| anyhow::anyhow!("display_handle: {e}"))?;
    let surface = unsafe {
        instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
            raw_window_handle: *raw_handle.as_ref(),
            raw_display_handle: Some(*display_handle.as_ref()),
        })
    }
    .context("create wgpu surface")?;

    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: Some(&surface),
        force_fallback_adapter: false,
    }))
    .context("request adapter")?;

    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("GearX Editor Device"),
        required_features: wgpu::Features::empty(),
        required_limits: wgpu::Limits::default(),
        memory_hints: wgpu::MemoryHints::MemoryUsage,
        experimental_features: wgpu::ExperimentalFeatures::default(),
        trace: wgpu::Trace::Off,
    }))
    .context("request device")?;

    let surface_caps = surface.get_capabilities(&adapter);
    let surface_format = surface_caps
        .formats
        .iter()
        .find(|f| f.is_srgb())
        .copied()
        .unwrap_or(surface_caps.formats[0]);

    let surface_config = wgpu::SurfaceConfiguration {
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        format: surface_format,
        width: 1280,
        height: 720,
        present_mode: wgpu::PresentMode::Fifo,
        alpha_mode: wgpu::CompositeAlphaMode::Opaque,
        view_formats: vec![],
        desired_maximum_frame_latency: 1,
    };
    surface.configure(&device, &surface_config);

    info!(
        target: "gearx::editor",
        "GPU: {:?} (format: {:?}, 1280x720)",
        adapter.get_info().backend,
        surface_format,
    );

    // Initialize egui-winit state + egui-wgpu renderer.
    let egui_ctx = EguiContext::default();
    let egui_state = EguiWinitState::new(
        egui_ctx.clone(),
        egui::ViewportId::ROOT,
        &window,  // display_target — for IME / clipboard integration
        None,     // native_pixels_per_point — auto from window scale factor
        None,     // theme — auto
        None,     // max_texture_side
    );
    let egui_renderer = egui_wgpu::Renderer::new(
        &device,
        surface_format,
        egui_wgpu::RendererOptions::default(),
    );

    let mut handler = EditorHandler {
        app,
        play_scene,
        window,
        surface: Some(surface),
        device: Some(device),
        queue: Some(queue),
        surface_config: Some(surface_config),
        egui_state: Some(egui_state),
        egui_renderer: Some(egui_renderer),
        size: (1280, 720),
        last_frame: Instant::now(),
        frame_count: 0,
    };

    event_loop
        .run(move |event, ctx| {
            ctx.set_control_flow(winit::event_loop::ControlFlow::Poll);

            match event {
                Event::WindowEvent { event, .. } => {
                    // Let egui-winit process the window event first.
                    if let Some(ref mut es) = handler.egui_state {
                        let _ = es.on_window_event(&handler.window, &event);
                    }
                    // Then move the event into our handler.
                    handler.on_window_event(event, ctx);
                }
                Event::AboutToWait => {
                    handler.window.request_redraw();
                }
                _ => {}
            }
        })
        .map_err(|e| anyhow::anyhow!("event loop error: {e}"))?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Editor handler state
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Editor handler state
// ---------------------------------------------------------------------------

struct EditorHandler {
    app: EditorApp,
    play_scene: Option<String>,

    window: Window,
    surface: Option<wgpu::Surface<'static>>,
    device: Option<wgpu::Device>,
    queue: Option<wgpu::Queue>,
    surface_config: Option<wgpu::SurfaceConfiguration>,
    egui_state: Option<EguiWinitState>,
    egui_renderer: Option<egui_wgpu::Renderer>,
    size: (u32, u32),
    last_frame: Instant,
    frame_count: u64,
}

impl EditorHandler {
    fn on_window_event(&mut self, event: WindowEvent, ctx: &winit::event_loop::ActiveEventLoop) {
        match event {
            WindowEvent::CloseRequested => {
                info!(target: "gearx::editor", "CloseRequested — quitting");
                self.app.quit();
                ctx.exit();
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
                info!(target: "gearx::editor", "Esc — quitting");
                self.app.quit();
                ctx.exit();
            }
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        physical_key: PhysicalKey::Code(KeyCode::F5),
                        state: ElementState::Pressed,
                        ..
                    },
                ..
            } => {
                match self.app.mode() {
                    EditorMode::Editor => {
                        info!(target: "gearx::editor", "F5 — play");
                        self.app.play();
                    }
                    EditorMode::Playing => {
                        info!(target: "gearx::editor", "F5 — stop");
                        self.app.stop();
                    }
                    EditorMode::Paused => {
                        info!(target: "gearx::editor", "F5 — resume");
                        self.app.play();
                    }
                }
            }
            WindowEvent::Resized(size) => {
                if size.width == 0 || size.height == 0 {
                    return;
                }
                self.size = (size.width.max(1), size.height.max(1));
                if let (Some(surface), Some(device), Some(cfg)) = (
                    self.surface.as_ref(),
                    self.device.as_ref(),
                    self.surface_config.as_mut(),
                ) {
                    cfg.width = self.size.0;
                    cfg.height = self.size.1;
                    surface.configure(device, cfg);
                }
            }
            WindowEvent::RedrawRequested => {
                self.render_egui_frame();
                self.frame_count += 1;
                self.last_frame = Instant::now();
                self.window.request_redraw();
            }
            _ => {}
        }
    }

    fn render_egui_frame(&mut self) {
        let egui_state = self.egui_state.as_mut().expect("egui_state");
        let egui_renderer = self.egui_renderer.as_mut().expect("egui_renderer");
        let device = self.device.as_ref().expect("device");
        let queue = self.queue.as_ref().expect("queue");
        // Clone the context (cheap — Arc-backed) so we don't fight the
        // borrow checker: take_egui_input and handle_platform_output
        // both take &mut egui_state.
        let ctx = egui_state.egui_ctx().clone();

        // Build the RawInput from egui-winit state (feeds IME, clipboard, etc.)
        let raw_input = egui_state.take_egui_input(&self.window);

        let mode = self.app.mode();
        let play_scene = self.play_scene.clone();
        let frame = self.frame_count;
        let dt = self.last_frame.elapsed().as_secs_f32().max(0.0001);
        let size = self.size;

        let full: FullOutput = ctx.run_ui(raw_input, |ui| {
            paint_editor_ui(ui, mode, play_scene.as_deref(), frame, dt, size);
        });

        // Process egui output: cursor, open_url, etc.
        egui_state.handle_platform_output(&self.window, full.platform_output);

        // Paint tessellated primitives via egui-wgpu
        for (id, delta) in full.textures_delta.set.iter() {
            egui_renderer.update_texture(device, queue, *id, delta);
        }
        let paint_jobs = ctx.tessellate(full.shapes, full.pixels_per_point);
        let screen_descriptor = egui_wgpu::ScreenDescriptor {
            size_in_pixels: [self.size.0, self.size.1],
            pixels_per_point: full.pixels_per_point,
        };
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("Editor Egui Encoder"),
        });
        egui_renderer.update_buffers(device, queue, &mut encoder, &paint_jobs, &screen_descriptor);
        for id in &full.textures_delta.free {
            egui_renderer.free_texture(id);
        }

        // Present the wgpu surface.
        let surface = self.surface.as_ref().unwrap();
        let frame = match surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(f) => f,
            wgpu::CurrentSurfaceTexture::Suboptimal(f) => f,
            other => {
                warn!(target: "gearx::editor", "surface acquire failed: {:?}", std::mem::discriminant(&other));
                return;
            }
        };
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());

        // egui-wgpu 0.34 requires `RenderPass<'static>`, but wgpu 29's
        // `begin_render_pass` returns a pass tied to the encoder's lifetime.
        // The well-known workaround is to extend the lifetime with `transmute`
        // (safe in practice: the encoder outlives this scope, and we drop
        // the pass before `encoder.finish()`).
        let mut encoder = encoder;
        {
            let mut rpass: wgpu::RenderPass<'_> =
                encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("Editor Egui Pass"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color {
                                r: 0.07,
                                g: 0.09,
                                b: 0.12,
                                a: 1.0,
                            }),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
            // SAFETY: the encoder (`encoder`) outlives `rpass`, and `rpass` is
            // dropped before `encoder.finish()` is called. Extending the
            // lifetime to `'static` is sound here.
            let rpass_static: &mut wgpu::RenderPass<'static> = unsafe {
                std::mem::transmute(&mut rpass)
            };
            egui_renderer.render(rpass_static, &paint_jobs, &screen_descriptor);
        }
        queue.submit(std::iter::once(encoder.finish()));
        frame.present();
    }
}

// ---------------------------------------------------------------------------
// UI paint — kept tiny; E1.3 replaces this with a 5-panel `egui_dock` layout.
// ---------------------------------------------------------------------------

fn paint_editor_ui(
    ui: &mut Ui,
    mode: EditorMode,
    play_scene: Option<&str>,
    frame: u64,
    dt: f32,
    size: (u32, u32),
) {
    // Top bar
    egui::Panel::top("editor_top_bar").show_inside(ui, |ui| {
        ui.horizontal(|ui| {
            ui.heading("GearX Editor");
            ui.separator();
            let mode_label = match mode {
                EditorMode::Editor => "Editor",
                EditorMode::Playing => "Playing",
                EditorMode::Paused => "Paused",
            };
            ui.colored_label(Color32::LIGHT_BLUE, mode_label);
            ui.separator();
            if let Some(scene) = play_scene {
                ui.label(format!("Scene: {scene}"));
            } else {
                ui.label("Scene: <unsaved>");
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(format!("{}x{}", size.0, size.1));
            });
        });
    });

    // Bottom status
    egui::Panel::bottom("editor_status_bar").show_inside(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(format!("frame={frame}"));
            ui.separator();
            ui.label(format!("fps={:.1}", 1.0 / dt));
            ui.separator();
            ui.label("F5: play/stop");
            ui.separator();
            ui.label("Esc: quit");
        });
    });

    // Central placeholder — the 5-panel layout goes here in E1.3.
    egui::CentralPanel::default().show_inside(ui, |ui| {
        ui.vertical_centered(|ui| {
            ui.add_space(80.0);
            ui.heading("Viewport");
            ui.add_space(8.0);
            ui.label(format!(
                "GearX-Pro editor - minimal E1.2 runtime.\nResolution: {}x{}",
                size.0, size.1
            ));
            ui.add_space(16.0);
            ui.label("E1.3 will replace this with the 5-panel dock layout:");
            ui.label("  * Agent panel (left)");
            ui.label("  * Viewport (center)");
            ui.label("  * Hierarchy / Inspector / Asset Browser (right)");
            ui.label("  * Console / Asset Browser / Scene (bottom)");
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editor_app_quit_flag_lets_loop_exit() {
        let mut app = EditorApp::new();
        assert!(!app.should_quit());
        app.quit();
        assert!(app.should_quit());
    }
}
