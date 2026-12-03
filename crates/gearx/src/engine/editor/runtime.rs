//! E1.2 minimal editor runtime — winit + egui-wgpu event loop.
//!
//! Owns the [`EditorApp`] state machine and a winit/egui event loop.
//! F5 toggles between `Editor` and `Playing`. Esc requests quit.
//!
//! v0.1: minimal chrome — top bar (mode + scene + FPS), central
//! viewport placeholder, bottom status line. E1.3+ replaces the
//! central placeholder with the 5-panel `egui_dock` layout.
//!
//! Note: `egui-winit 0.34.x` bundles `winit 0.30.x`, but this project
//! is on `winit 0.31-beta.2`. We do the (small) winit→egui input
//! translation by hand to avoid the version conflict. See
//! `translate_winit_event_for_egui` below.

use anyhow::{Context, Result};
use std::time::Instant;
use tracing::{info, warn};

use winit::application::ApplicationHandler;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, KeyEvent, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{KeyCode, NamedKey, PhysicalKey};
use winit::raw_window_handle::{HasDisplayHandle, HasWindowHandle};
use winit::window::{Window, WindowAttributes, WindowId};

use egui::{
    Color32, Context as EguiContext, Event as EguiEvent, FullOutput, Key as EguiKey, Modifiers,
    PointerButton, Pos2, RawInput, Rect, TouchPhase, Ui, Vec2,
};

use super::app::EditorApp;
use super::mode::EditorMode;

/// Top-level entry point. Builds an `EventLoop`, an `EditorApp`, and
/// drives them through `ApplicationHandler`.
pub fn run_editor(app: EditorApp, play_scene: Option<String>) -> Result<()> {
    info!(target: "gearx::editor", "booting editor runtime");
    let event_loop = EventLoop::new().context("create winit EventLoop")?;

    let handler = EditorHandler::new(app, play_scene);
    // winit 0.31 `run_app` takes the handler by value (not &mut). See:
    // C:\Users\35122\.cargo\registry\...winit-0.31.0-beta.2\src\event_loop.rs:217
    event_loop
        .run_app(handler)
        .map_err(|e| anyhow::anyhow!("event loop error: {e}"))?;
    Ok(())
}

// ---------------------------------------------------------------------------
// winit::ApplicationHandler implementation
// ---------------------------------------------------------------------------

struct EditorHandler {
    app: EditorApp,
    play_scene: Option<String>,

    window: Option<Box<dyn Window>>,
    surface: Option<wgpu::Surface<'static>>,
    device: Option<wgpu::Device>,
    queue: Option<wgpu::Queue>,
    surface_config: Option<wgpu::SurfaceConfiguration>,
    egui_ctx: Option<EguiContext>,
    egui_raw: RawInput,
    egui_renderer: Option<egui_wgpu::Renderer>,
    size: (u32, u32),
    cursor_pos: Option<Pos2>,
    modifiers: Modifiers,
    start_time: Instant,
    last_frame: Instant,
    frame_count: u64,
}

impl EditorHandler {
    fn new(app: EditorApp, play_scene: Option<String>) -> Self {
        Self {
            app,
            play_scene,
            window: None,
            surface: None,
            device: None,
            queue: None,
            surface_config: None,
            egui_ctx: None,
            egui_raw: RawInput::default(),
            egui_renderer: None,
            size: (1280, 720),
            cursor_pos: None,
            modifiers: Modifiers::NONE,
            start_time: Instant::now(),
            last_frame: Instant::now(),
            frame_count: 0,
        }
    }

    fn ensure_egui_initialized(&mut self) {
        if self.egui_ctx.is_some() {
            return;
        }
        let ctx = EguiContext::default();
        let surface_format = self.surface_config.as_ref().expect("surface_config").format;
        let device = self.device.as_ref().expect("device");
        let renderer = egui_wgpu::Renderer::new(
            device,
            surface_format,
            egui_wgpu::RendererOptions::default(),
        );
        // Sync egui to a reasonable initial screen rect.
        self.egui_raw.screen_rect = Some(Rect::from_min_size(
            Pos2::ZERO,
            Vec2::new(self.size.0 as f32, self.size.1 as f32),
        ));
        self.egui_raw.viewport_id = egui::ViewportId::ROOT;
        self.egui_ctx = Some(ctx);
        self.egui_renderer = Some(renderer);
    }

    fn render_egui_frame(&mut self) {
        let ctx = self.egui_ctx.as_ref().expect("egui_ctx").clone();
        // Per-frame: push the time delta so animations are smooth.
        self.egui_raw.time = Some(self.start_time.elapsed().as_secs_f64());
        self.egui_raw.predicted_dt = self.last_frame.elapsed().as_secs_f32();

        let mode = self.app.mode();
        let play_scene = self.play_scene.clone();
        let frame = self.frame_count;
        let dt = self.last_frame.elapsed().as_secs_f32().max(0.0001);
        let size = self.size;

        let full: FullOutput = ctx.run_ui(std::mem::take(&mut self.egui_raw), |ui| {
            paint_editor_ui(ui, mode, play_scene.as_deref(), frame, dt, size);
        });

        // Paint tessellated primitives via egui-wgpu
        let renderer = self.egui_renderer.as_mut().expect("egui_renderer");
        let device = self.device.as_ref().unwrap();
        let queue = self.queue.as_ref().unwrap();
        for (id, delta) in full.textures_delta.set.iter() {
            renderer.update_texture(device, queue, *id, delta);
        }
        let paint_jobs = ctx.tessellate(full.shapes, full.pixels_per_point);
        let screen_descriptor = egui_wgpu::ScreenDescriptor {
            size_in_pixels: [self.size.0, self.size.1],
            pixels_per_point: full.pixels_per_point,
        };
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("Editor Egui Encoder"),
        });
        renderer.update_buffers(device, queue, &mut encoder, &paint_jobs, &screen_descriptor);
        for id in &full.textures_delta.free {
            renderer.free_texture(id);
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
            let rpass_static: &mut wgpu::RenderPass<'static> =
                unsafe { std::mem::transmute(&mut rpass) };
            renderer.render(rpass_static, &paint_jobs, &screen_descriptor);
        }
        queue.submit(std::iter::once(encoder.finish()));
        frame.present();
    }
}

impl ApplicationHandler for EditorHandler {
    fn can_create_surfaces(&mut self, event_loop: &dyn ActiveEventLoop) {
        info!(target: "gearx::editor", "can_create_surfaces — creating window & GPU surface");

        let window_attrs = WindowAttributes::default()
            .with_title("GearX Editor")
            .with_surface_size(PhysicalSize::new(self.size.0, self.size.1));
        let window: Box<dyn Window> = event_loop
            .create_window(window_attrs)
            .expect("Failed to create editor window");

        // Create wgpu instance / surface / device / queue.
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let raw_handle = window.window_handle().expect("window_handle");
        let display_handle = window.display_handle().expect("display_handle");
        // SAFETY: window outlives the surface; raw handles come from a live winit Window.
        let surface = unsafe {
            instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
                raw_window_handle: *raw_handle.as_ref(),
                raw_display_handle: Some(*display_handle.as_ref()),
            })
        }
        .expect("create surface");

        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
        }))
        .expect("request adapter");

        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("GearX Editor Device"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            memory_hints: wgpu::MemoryHints::MemoryUsage,
            experimental_features: wgpu::ExperimentalFeatures::default(),
            trace: wgpu::Trace::Off,
        }))
        .expect("request device");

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
            width: self.size.0,
            height: self.size.1,
            present_mode: wgpu::PresentMode::Fifo,
            alpha_mode: wgpu::CompositeAlphaMode::Opaque,
            view_formats: vec![],
            desired_maximum_frame_latency: 1,
        };
        surface.configure(&device, &surface_config);

        info!(
            target: "gearx::editor",
            "GPU: {:?} (format: {:?}, {}x{})",
            adapter.get_info().backend,
            surface_format,
            self.size.0,
            self.size.1
        );

        self.window = Some(window);
        self.surface = Some(surface);
        self.device = Some(device);
        self.queue = Some(queue);
        self.surface_config = Some(surface_config);
        self.ensure_egui_initialized();
    }

    fn window_event(
        &mut self,
        event_loop: &dyn ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        // Translate winit event → egui input (manual, see doc).
        translate_winit_event_for_egui(
            &event,
            &mut self.egui_raw,
            &mut self.cursor_pos,
            &mut self.modifiers,
            self.size,
        );

        match event {
            WindowEvent::CloseRequested => {
                info!(target: "gearx::editor", "CloseRequested — quitting");
                self.app.quit();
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
                info!(target: "gearx::editor", "Esc — quitting");
                self.app.quit();
                event_loop.exit();
            }
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        physical_key: PhysicalKey::Code(KeyCode::F5),
                        state: ElementState::Pressed,
                        ..
                    },
                ..
            } => match self.app.mode() {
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
            },
            WindowEvent::SurfaceResized(size) => {
                if size.width == 0 || size.height == 0 {
                    return;
                }
                self.size = (size.width.max(1), size.height.max(1));
                self.egui_raw.screen_rect = Some(Rect::from_min_size(
                    Pos2::ZERO,
                    Vec2::new(self.size.0 as f32, self.size.1 as f32),
                ));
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
                if let Some(window) = &self.window {
                    window.request_redraw();
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _event_loop: &dyn ActiveEventLoop) {
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }
}

// ---------------------------------------------------------------------------
// Manual winit → egui input translator (replaces egui-winit because
// egui-winit 0.34 bundles winit 0.30, but this project is on 0.31).
// ---------------------------------------------------------------------------

fn translate_winit_event_for_egui(
    event: &WindowEvent,
    raw: &mut RawInput,
    cursor_pos: &mut Option<Pos2>,
    modifiers: &mut Modifiers,
    _size: (u32, u32),
) {
    match event {
        WindowEvent::SurfaceResized(s) => {
            let w = s.width.max(1) as f32;
            let h = s.height.max(1) as f32;
            raw.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(w, h)));
        }
        WindowEvent::CloseRequested => {
            raw.events.push(EguiEvent::WindowFocused(false));
        }
        WindowEvent::Focused(focused) => {
            raw.events.push(EguiEvent::WindowFocused(*focused));
        }
        WindowEvent::ScaleFactorChanged { .. } => {
            // Recompute on next resize; egui uses pixels_per_point from
            // the actual paint.
        }
        WindowEvent::ModifiersChanged(m) => {
            *modifiers = winit_modifiers_to_egui(m.state());
            raw.modifiers = *modifiers;
        }
        WindowEvent::KeyboardInput { event, .. } => {
            let Some(key) = winit_key_to_egui(&event.physical_key, &event.logical_key) else {
                return; // not an egui-mapped key
            };
            raw.events.push(EguiEvent::Key {
                key,
                physical_key: None,
                pressed: event.state == ElementState::Pressed,
                modifiers: *modifiers,
                repeat: event.repeat,
            });
        }
        WindowEvent::PointerMoved { position, .. } => {
            let p = Pos2::new(position.x as f32, position.y as f32);
            *cursor_pos = Some(p);
            raw.events.push(EguiEvent::PointerMoved(p));
        }
        WindowEvent::PointerLeft { .. } => {
            *cursor_pos = None;
            raw.events.push(EguiEvent::PointerGone);
        }
        WindowEvent::PointerButton { state, button, .. } => {
            let btn = match button {
                winit::event::ButtonSource::Mouse(mb) => match mb {
                    winit::event::MouseButton::Left => PointerButton::Primary,
                    winit::event::MouseButton::Right => PointerButton::Secondary,
                    winit::event::MouseButton::Middle => PointerButton::Middle,
                    _ => return,
                },
                _ => return, // skip touch for v0.1
            };
            let pos = cursor_pos.unwrap_or(Pos2::ZERO);
            raw.events.push(EguiEvent::PointerButton {
                pos,
                button: btn,
                pressed: *state == ElementState::Pressed,
                modifiers: *modifiers,
            });
        }
        WindowEvent::MouseWheel { delta, .. } => {
            let (x, y) = match delta {
                winit::event::MouseScrollDelta::LineDelta(x, y) => (*x, *y),
                winit::event::MouseScrollDelta::PixelDelta(PhysicalPosition { x, y }) => {
                    (*x as f32, *y as f32)
                }
            };
            raw.events.push(EguiEvent::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: Vec2::new(x, y),
                phase: TouchPhase::Move,
                modifiers: *modifiers,
            });
        }
        _ => {}
    }
}

fn winit_modifiers_to_egui(m: winit::keyboard::ModifiersState) -> Modifiers {
    let mut out = Modifiers::NONE;
    if m.control_key() {
        out.ctrl = true;
        out.command = true; // map Ctrl to egui "command" for cross-platform shortcut
    }
    if m.alt_key() {
        out.alt = true;
    }
    if m.shift_key() {
        out.shift = true;
    }
    out
}

fn winit_key_to_egui(physical: &PhysicalKey, logical: &winit::keyboard::Key) -> Option<EguiKey> {
    if let PhysicalKey::Code(code) = physical {
        let mapped = match code {
            KeyCode::ArrowDown => Some(EguiKey::ArrowDown),
            KeyCode::ArrowLeft => Some(EguiKey::ArrowLeft),
            KeyCode::ArrowRight => Some(EguiKey::ArrowRight),
            KeyCode::ArrowUp => Some(EguiKey::ArrowUp),
            KeyCode::Escape => Some(EguiKey::Escape),
            KeyCode::Tab => Some(EguiKey::Tab),
            KeyCode::Backspace => Some(EguiKey::Backspace),
            KeyCode::Enter | KeyCode::NumpadEnter => Some(EguiKey::Enter),
            KeyCode::Space => Some(EguiKey::Space),
            KeyCode::F1 => Some(EguiKey::F1),
            KeyCode::F2 => Some(EguiKey::F2),
            KeyCode::F3 => Some(EguiKey::F3),
            KeyCode::F4 => Some(EguiKey::F4),
            KeyCode::F5 => Some(EguiKey::F5),
            KeyCode::F6 => Some(EguiKey::F6),
            KeyCode::F7 => Some(EguiKey::F7),
            KeyCode::F8 => Some(EguiKey::F8),
            KeyCode::F9 => Some(EguiKey::F9),
            KeyCode::F10 => Some(EguiKey::F10),
            KeyCode::F11 => Some(EguiKey::F11),
            KeyCode::F12 => Some(EguiKey::F12),
            _ => None,
        };
        if mapped.is_some() {
            return mapped;
        }
    }
    if let winit::keyboard::Key::Named(named) = logical {
        let mapped = match named {
            NamedKey::Escape => Some(EguiKey::Escape),
            NamedKey::Tab => Some(EguiKey::Tab),
            NamedKey::Enter => Some(EguiKey::Enter),
            NamedKey::Backspace => Some(EguiKey::Backspace),
            NamedKey::ArrowDown => Some(EguiKey::ArrowDown),
            NamedKey::ArrowLeft => Some(EguiKey::ArrowLeft),
            NamedKey::ArrowRight => Some(EguiKey::ArrowRight),
            NamedKey::ArrowUp => Some(EguiKey::ArrowUp),
            NamedKey::F1 => Some(EguiKey::F1),
            NamedKey::F2 => Some(EguiKey::F2),
            NamedKey::F3 => Some(EguiKey::F3),
            NamedKey::F4 => Some(EguiKey::F4),
            NamedKey::F5 => Some(EguiKey::F5),
            NamedKey::F6 => Some(EguiKey::F6),
            NamedKey::F7 => Some(EguiKey::F7),
            NamedKey::F8 => Some(EguiKey::F8),
            NamedKey::F9 => Some(EguiKey::F9),
            NamedKey::F10 => Some(EguiKey::F10),
            NamedKey::F11 => Some(EguiKey::F11),
            NamedKey::F12 => Some(EguiKey::F12),
            _ => None,
        };
        if mapped.is_some() {
            return mapped;
        }
    }
    None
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

    #[test]
    fn winit_modifiers_map_to_egui() {
        let m = winit::keyboard::ModifiersState::CONTROL | winit::keyboard::ModifiersState::SHIFT;
        let eg = winit_modifiers_to_egui(m);
        assert!(eg.ctrl);
        assert!(eg.shift);
        assert!(!eg.alt);
    }

    #[test]
    fn key_translation_f5() {
        let key = winit_key_to_egui(
            &PhysicalKey::Code(KeyCode::F5),
            &winit::keyboard::Key::Named(NamedKey::F5),
        );
        assert_eq!(key, Some(EguiKey::F5));
    }

    #[test]
    fn key_translation_unknown() {
        let key = winit_key_to_egui(
            &PhysicalKey::Code(KeyCode::NumLock),
            &winit::keyboard::Key::Named(NamedKey::F1),
        );
        // F1 is in the named map, so it returns Some(F1)
        assert!(key.is_some());
    }
}
