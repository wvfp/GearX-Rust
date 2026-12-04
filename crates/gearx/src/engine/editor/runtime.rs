//! Editor runtime — winit + egui-wgpu event loop.
//!
//! Owns the [`EditorApp`] state machine, the editor world
//! ([`EngineRuntime`]), the dock layout (E1.3) and the viewport (E1.4).
//! F5 toggles between `Editor` and `Playing`. Esc requests quit.
//!
//! Layout: left Agent panel, center viewport, right dock
//! (Hierarchy / Inspector / Assets), bottom dock (Console / Status / Log),
//! plus a top toolbar and bottom status line.
//!
//! Note: `egui-winit 0.34.x` bundles `winit 0.30.x`, but this project
//! is on `winit 0.31-beta.2`. We do the (small) winit→egui input
//! translation by hand to avoid the version conflict. See
//! `translate_winit_event_for_egui` below.

use anyhow::{Context, Result};
use glam::Vec2;
use std::path::{Path, PathBuf};
use std::time::Instant;
use tracing::{info, warn};

use winit::application::ApplicationHandler;
use winit::cursor::Cursor as WinitCursor;
use winit::dpi::{LogicalPosition, LogicalSize, PhysicalPosition};
use winit::event::{ElementState, Ime, KeyEvent, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, NamedKey, PhysicalKey};
use winit::raw_window_handle::{HasDisplayHandle, HasWindowHandle};
use winit::window::{
    ImeCapabilities, ImeEnableRequest, ImeRequest, ImeRequestData, Window, WindowAttributes,
    WindowId,
};

use egui::{
    Color32, Context as EguiContext, CursorIcon as EguiCursorIcon, Event as EguiEvent, FullOutput,
    Key as EguiKey, Modifiers, PlatformOutput, PointerButton, Pos2, RawInput, Rect, TouchPhase, Ui,
    Vec2 as EguiVec2, ViewportId, ViewportInfo,
};

use super::agent::protocol::AgentMessage;
use super::agent::screenshot;
use super::agent::{AgentPanel, EditorContext, HostRequest, PlayCommand};
use super::app::EditorApp;
use super::asset_editors::AssetEditors;
use super::chrome::asset_browser::AssetPanelState;
use super::chrome::viewport::{ViewportRenderer, ViewportState, BASE_VIEW_HEIGHT};
use super::commands::{CommandStack, SpawnEntityCommand};
use super::docking::{BottomTabViewer, Docking, RightTabViewer, TabState};
use super::mode::EditorMode;
use super::play_agent;
use super::play_world::PlayWorldManager;
use super::selection::SelectionResource;
use super::tools::{move_tool, select, ToolMode};

use crate::engine::assets::{AssetEvent, AssetServer, ProjectConfig};
use crate::engine::audio::AudioManager;
use crate::engine::ecs::components::{NameComponent, SpriteComponent};
use crate::engine::render::AtlasRegistry;
use crate::engine::runtime::EngineRuntime;

/// Top-level entry point. Builds an `EventLoop`, an `EditorApp`, and
/// drives them through `ApplicationHandler`.
pub fn run_editor(
    app: EditorApp,
    play_scene: Option<String>,
    project_root: Option<PathBuf>,
) -> Result<()> {
    info!(target: "gearx::editor", "booting editor runtime");
    let event_loop = EventLoop::new().context("create winit EventLoop")?;

    let handler = EditorHandler::new(app, play_scene, project_root);
    // winit 0.31 `run_app` takes the handler by value (not &mut). See:
    // C:\Users\35122\.cargo\registry\...winit-0.31.0-beta.2\src\event_loop.rs:217
    event_loop
        .run_app(handler)
        .map_err(|e| anyhow::anyhow!("event loop error: {e}"))?;
    Ok(())
}

/// Replace the placeholder authoring scene with the RON file at `path`.
/// Returns `false` (keeping the placeholder) when the file cannot load.
fn load_startup_scene(runtime: &mut EngineRuntime, path: &Path) -> bool {
    match crate::engine::scene::load(path) {
        Ok(scene) => {
            let count = scene.entities.len();
            crate::engine::scene::apply_to_world(runtime.world_mut(), &scene);
            info!(target: "gearx::editor", "loaded startup scene {} ({count} entities)", path.display());
            true
        }
        Err(e) => {
            warn!(target: "gearx::editor", "failed to load startup scene {}: {e}", path.display());
            false
        }
    }
}

/// Asset root for the discovered project, or the legacy `<cwd>/assets`.
fn project_asset_root(project: Option<&(PathBuf, ProjectConfig)>, cwd: &Path) -> PathBuf {
    match project {
        Some((root, config)) => config.asset_root(root),
        None => cwd.join("assets"),
    }
}

/// Resolve a `--play` argument against the project's scene directory.
fn resolve_scene_arg(project: Option<&(PathBuf, ProjectConfig)>, scene: &str) -> PathBuf {
    let path = Path::new(scene);
    match project {
        Some((root, config)) => config.resolve_scene(root, path),
        None => path.to_path_buf(),
    }
}

/// Replace the editor world with a freshly loaded scene. Clears the
/// undo history and the current selection. Used by hot reload.
fn reload_scene(
    world: &mut bevy_ecs::prelude::World,
    commands: &mut CommandStack,
    selection: &mut SelectionResource,
    path: &Path,
) -> bool {
    match crate::engine::scene::load(path) {
        Ok(scene) => {
            crate::engine::scene::apply_to_world(world, &scene);
            commands.clear();
            selection.select(None);
            info!(target: "gearx::editor", "hot-reloaded scene {} ({} entities)", path.display(), scene.entities.len());
            true
        }
        Err(e) => {
            warn!(target: "gearx::editor", "hot-reload scene {} failed: {e}", path.display());
            false
        }
    }
}

/// Populate a small authoring scene so the viewport has something to
/// show. E1.5 lists these entities in the Hierarchy panel; scene loading
/// (E1.8) replaces the placeholder content.
fn spawn_editor_scene(runtime: &mut EngineRuntime) {
    runtime
        .world_mut()
        .insert_resource(AtlasRegistry::default());

    let colors: [[f32; 3]; 5] = [
        [0.90, 0.25, 0.30],
        [0.25, 0.80, 0.45],
        [0.25, 0.55, 0.95],
        [0.95, 0.80, 0.25],
        [0.80, 0.40, 0.90],
    ];
    let world = runtime.world_mut();
    // Backdrop.
    world.spawn((
        NameComponent("Backdrop".into()),
        SpriteComponent::solid(Vec2::ZERO, Vec2::new(12.0, 7.0), [0.10, 0.13, 0.18]).with_z(-10.0),
    ));
    for (i, color) in colors.iter().enumerate() {
        let x = -4.0 + i as f32 * 2.0;
        world.spawn((
            NameComponent(format!("Sprite {}", i + 1)),
            SpriteComponent::solid(Vec2::new(x, 0.0), Vec2::splat(1.2), *color)
                .with_z(i as f32 * 0.1),
        ));
    }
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
    /// OS scale factor: physical pixels per logical point.
    scale_factor: f32,
    cursor_pos: Option<Pos2>,
    modifiers: Modifiers,
    /// Last cursor icon pushed to the window (avoids redundant updates).
    cursor_icon: EguiCursorIcon,
    /// Last IME cursor rectangle sent to the window, in points.
    ime_cursor: Option<Rect>,
    /// Set while an IME composition is in progress; keyboard text is then
    /// ignored in favour of the IME `Commit` event.
    ime_composing: bool,
    /// Exponential moving average of the frame delta, for a stable FPS label.
    smoothed_dt: f32,
    start_time: Instant,
    last_frame: Instant,
    frame_count: u64,

    /// Editor world (scene being authored).
    runtime: EngineRuntime,
    docking: Docking,
    tab_path: PathBuf,
    viewport_state: ViewportState,
    viewport: Option<ViewportRenderer>,
    selection: SelectionResource,
    asset_panel: AssetPanelState,
    play: Option<PlayWorldManager>,
    commands: CommandStack,
    agent: AgentPanel,
    /// Side effects queued by agent tools, drained after the egui frame.
    host_requests: Vec<HostRequest>,
    screenshot_seq: u64,
    tool_mode: ToolMode,
    move_drag: Option<move_tool::MoveDrag>,
    asset_editors: AssetEditors,
    /// OS clipboard used by egui text fields (copy / cut / paste).
    clipboard: Option<arboard::Clipboard>,
    /// Shared async loader + file watcher (R4).
    assets: AssetServer,
    /// Discovered project root and config, when a `project.gearx` exists.
    project: Option<(PathBuf, ProjectConfig)>,
    /// Scene path currently shown, used to match hot-reload events.
    watched_scene: Option<PathBuf>,
}

impl EditorHandler {
    fn new(app: EditorApp, play_scene: Option<String>, project_root: Option<PathBuf>) -> Self {
        let cwd = std::env::current_dir().unwrap_or_default();
        let project = project_root
            .as_deref()
            .and_then(|root| {
                ProjectConfig::load(root)
                    .ok()
                    .map(|config| (root.to_path_buf(), config))
            })
            .or_else(|| ProjectConfig::discover(&cwd));
        let asset_root = project_asset_root(project.as_ref(), &cwd);
        let scenes_root = project
            .as_ref()
            .map(|(root, config)| config.scene_dir(root))
            .unwrap_or_else(|| cwd.join("scenes"));

        let assets = AssetServer::new(2);
        let mut runtime = EngineRuntime::new();
        spawn_editor_scene(&mut runtime);
        runtime.world_mut().insert_resource(assets.clone());

        let resolved_scene = play_scene
            .as_deref()
            .map(|scene| resolve_scene_arg(project.as_ref(), scene));
        if let Some(path) = resolved_scene.as_deref() {
            load_startup_scene(&mut runtime, path);
        }

        if asset_root.is_dir() {
            if let Err(e) = assets.watch(&asset_root) {
                warn!(target: "gearx::editor", "asset watcher failed: {e}");
            }
        }
        if scenes_root.is_dir() {
            if let Err(e) = assets.watch(&scenes_root) {
                warn!(target: "gearx::editor", "scene watcher failed: {e}");
            }
        }

        let tab_path = TabState::default_path();
        let tabs = TabState::load(&tab_path).unwrap_or_default();

        let mut handler = Self {
            app,
            play_scene: resolved_scene
                .as_ref()
                .map(|path| path.display().to_string()),
            window: None,
            surface: None,
            device: None,
            queue: None,
            surface_config: None,
            egui_ctx: None,
            egui_raw: RawInput::default(),
            egui_renderer: None,
            size: (1280, 720),
            scale_factor: 1.0,
            cursor_pos: None,
            modifiers: Modifiers::NONE,
            cursor_icon: EguiCursorIcon::default(),
            ime_cursor: None,
            ime_composing: false,
            smoothed_dt: 1.0 / 60.0,
            start_time: Instant::now(),
            last_frame: Instant::now(),
            frame_count: 0,
            runtime,
            docking: Docking::new(tabs),
            tab_path,
            viewport_state: ViewportState::new(),
            viewport: None,
            selection: SelectionResource::new(),
            asset_panel: AssetPanelState::new(asset_root),
            play: None,
            commands: CommandStack::new(),
            agent: AgentPanel::new(),
            host_requests: Vec::new(),
            screenshot_seq: 0,
            tool_mode: ToolMode::Select,
            move_drag: None,
            asset_editors: AssetEditors::default(),
            clipboard: arboard::Clipboard::new().ok(),
            assets,
            project,
            watched_scene: resolved_scene,
        };
        // `--play <scene>` boots straight into a running play world.
        if handler.app.mode().is_active() {
            handler.start_play();
        }
        handler
    }

    fn ensure_egui_initialized(&mut self) {
        if self.egui_ctx.is_some() {
            return;
        }
        let ctx = EguiContext::default();
        // egui's default fonts have no CJK glyphs; register a system font
        // so Chinese text renders instead of tofu boxes.
        match super::fonts::install(&ctx) {
            Some(path) => info!(target: "gearx::editor", "UI font: {}", path.display()),
            None => warn!(
                target: "gearx::editor",
                "no CJK UI font found (set {}); Chinese text may render as boxes",
                super::fonts::FONT_ENV
            ),
        }
        ctx.global_style_mut(|style| {
            style.visuals = egui::Visuals::dark();
            style.spacing.item_spacing = EguiVec2::new(8.0, 6.0);
            style.spacing.button_padding = EguiVec2::new(8.0, 4.0);
        });

        let surface_format = self.surface_config.as_ref().expect("surface_config").format;
        let device = self.device.as_ref().expect("device");
        let renderer = egui_wgpu::Renderer::new(
            device,
            surface_format,
            egui_wgpu::RendererOptions::default(),
        );
        // Sync egui to the initial screen rect, in points.
        self.egui_raw.screen_rect = Some(screen_rect_points(self.size, self.scale_factor));
        self.egui_raw.viewport_id = ViewportId::ROOT;
        self.egui_raw.viewports.insert(
            ViewportId::ROOT,
            ViewportInfo {
                native_pixels_per_point: Some(self.scale_factor),
                ..Default::default()
            },
        );
        self.egui_ctx = Some(ctx);
        self.egui_renderer = Some(renderer);
    }

    /// Persist the active tabs (called on shutdown).
    fn persist_tabs(&mut self) {
        self.docking.sync_active();
        if let Err(e) = self.docking.tabs.save(&self.tab_path) {
            warn!(target: "gearx::editor", "failed to save tab state: {e}");
        }
    }

    /// Snapshot the editor scene into a throwaway play runtime (E1.8).
    fn start_play(&mut self) {
        let mut manager = PlayWorldManager::new();
        manager.clone_from(self.runtime.world());
        // Textured sprites need the same GPU atlas registry; move it over
        // while playing and return it on stop.
        if let Some(atlas) = self.runtime.world_mut().remove_resource::<AtlasRegistry>() {
            if let Some(runtime) = manager.runtime_mut() {
                runtime.world_mut().insert_resource(atlas);
            }
        }
        // The asset server is a shared, cloneable handle; the play world
        // keeps its own resource entry referencing the same caches.
        if let Some(runtime) = manager.runtime_mut() {
            runtime.world_mut().insert_resource(self.assets.clone());
        }
        // Play-mode ECS agent shares the editor's tool registry.
        let registry = self.agent.registry();
        if let Some(runtime) = manager.runtime_mut() {
            play_agent::install(runtime, registry);
        }
        self.play = Some(manager);
    }

    /// Drop the play runtime, restoring shared resources (E1.8).
    fn stop_play(&mut self) {
        let Some(mut manager) = self.play.take() else {
            return;
        };
        manager.apply_to(self.runtime.world_mut());
        if let Some(atlas) = manager
            .runtime_mut()
            .and_then(|runtime| runtime.world_mut().remove_resource::<AtlasRegistry>())
        {
            self.runtime.world_mut().insert_resource(atlas);
        }
    }

    /// Drain [`AssetServer`] events: log loads/failures, hot-reload the
    /// current scene, and refresh loaded sounds.
    fn poll_asset_events(&mut self, mode: EditorMode) {
        for event in self.assets.poll() {
            match event {
                AssetEvent::Loaded { path, .. } => {
                    info!(target: "gearx::editor", "asset loaded: {}", path.display());
                }
                AssetEvent::Failed { path, message, .. } => {
                    warn!(target: "gearx::editor", "asset {} failed: {message}", path.display());
                }
                AssetEvent::Changed { path, .. } => self.handle_changed_asset(&path, mode),
            }
        }
    }

    fn handle_changed_asset(&mut self, path: &Path, mode: EditorMode) {
        let extension = path
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or_default();
        if extension.eq_ignore_ascii_case("ron") {
            if self.watched_scene.as_deref() != Some(path) {
                return;
            }
            if !mode.is_editor() {
                info!(target: "gearx::editor", "scene changed during play; stop (F5) to reload");
                return;
            }
            let (commands, selection) = (&mut self.commands, &mut self.selection);
            reload_scene(self.runtime.world_mut(), commands, selection, path);
        } else if extension.eq_ignore_ascii_case("ogg") || extension.eq_ignore_ascii_case("wav") {
            if let Some(mut manager) = self.runtime.world_mut().get_resource_mut::<AudioManager>() {
                if manager.reload_sound(path).is_some() {
                    info!(target: "gearx::editor", "hot-reloaded sound {}", path.display());
                }
            }
        }
    }

    /// Execute a tool side effect after the egui frame.
    fn handle_host_request(&mut self, request: HostRequest) {
        match request {
            HostRequest::Screenshot { path } => self.capture_screenshot(path),
            HostRequest::Play(command) => self.apply_play_command(command),
        }
    }

    /// Screenshots land in `<project>/screenshots`, or `./screenshots`.
    fn screenshot_dir(&self) -> PathBuf {
        match &self.project {
            Some((root, _)) => root.join("screenshots"),
            None => std::env::current_dir()
                .unwrap_or_default()
                .join("screenshots"),
        }
    }

    fn capture_screenshot(&mut self, requested: Option<PathBuf>) {
        let dir = self.screenshot_dir();
        let path = screenshot::resolve_path(&dir, requested.as_deref(), self.screenshot_seq);
        self.screenshot_seq += 1;

        let result = (|| -> Result<(u32, u32)> {
            let device = self
                .device
                .as_ref()
                .ok_or_else(|| anyhow::anyhow!("GPU device not ready"))?;
            let queue = self
                .queue
                .as_ref()
                .ok_or_else(|| anyhow::anyhow!("GPU queue not ready"))?;
            let viewport = self
                .viewport
                .as_ref()
                .ok_or_else(|| anyhow::anyhow!("viewport not ready"))?;
            let (rgba, (width, height)) = viewport.read_pixels(device, queue)?;
            let image = image::RgbaImage::from_raw(width, height, rgba)
                .ok_or_else(|| anyhow::anyhow!("screenshot buffer size mismatch"))?;
            if let Some(parent) = path.parent() {
                if !parent.as_os_str().is_empty() {
                    std::fs::create_dir_all(parent)?;
                }
            }
            image.save(&path)?;
            Ok((width, height))
        })();

        match result {
            Ok((width, height)) => {
                info!(
                    target: "gearx::editor",
                    "screenshot saved to {} ({width}x{height})", path.display()
                );
                self.agent.push_message(AgentMessage::ToolResult {
                    name: "take_screenshot".into(),
                    ok: true,
                    output: serde_json::json!({
                        "path": path.display().to_string(),
                        "width": width,
                        "height": height,
                    }),
                });
            }
            Err(error) => {
                warn!(target: "gearx::editor", "screenshot failed: {error}");
                self.agent.push_message(AgentMessage::ToolResult {
                    name: "take_screenshot".into(),
                    ok: false,
                    output: serde_json::json!(error.to_string()),
                });
            }
        }
    }

    fn apply_play_command(&mut self, command: PlayCommand) {
        match command {
            PlayCommand::Start => {
                if self.app.mode().is_editor() {
                    self.start_play();
                }
                self.app.play();
            }
            PlayCommand::Pause => self.app.pause(),
            PlayCommand::Stop => {
                self.stop_play();
                self.app.stop();
            }
            PlayCommand::Status => {}
        }
    }

    /// Mirror egui's cursor icon and IME cursor area into the OS window.
    fn apply_platform_output(&mut self, output: &PlatformOutput) {
        let Some(window) = self.window.as_ref() else {
            return;
        };
        if output.cursor_icon != self.cursor_icon {
            window.set_cursor(WinitCursor::from(winit_cursor_icon(output.cursor_icon)));
            self.cursor_icon = output.cursor_icon;
        }

        let Some(ime) = output.ime.as_ref() else {
            return;
        };
        let rect = ime.cursor_rect;
        if self.ime_cursor == Some(rect) {
            return;
        }
        self.ime_cursor = Some(rect);
        let data = ImeRequestData::default().with_cursor_area(
            LogicalPosition::new(rect.min.x as f64, rect.min.y as f64).into(),
            LogicalSize::new(rect.width().max(1.0) as f64, rect.height().max(1.0) as f64).into(),
        );
        if let Err(error) = window.request_ime_update(ImeRequest::Update(data)) {
            warn!(target: "gearx::editor", "IME cursor update failed: {error:?}");
        }
    }

    /// Put egui's copied text on the OS clipboard.
    fn set_clipboard_text(&mut self, text: String) {
        if self.clipboard.is_none() {
            self.clipboard = arboard::Clipboard::new().ok();
        }
        let Some(clipboard) = self.clipboard.as_mut() else {
            return;
        };
        if let Err(error) = clipboard.set_text(text) {
            warn!(target: "gearx::editor", "clipboard write failed: {error}");
        }
    }

    fn render_egui_frame(&mut self) {
        let ctx = self.egui_ctx.as_ref().expect("egui_ctx").clone();
        // `RawInput` is taken every frame, so the window size and DPI must
        // be republished here (not only at init).
        self.egui_raw.screen_rect = Some(screen_rect_points(self.size, self.scale_factor));
        self.egui_raw.viewports.insert(
            ViewportId::ROOT,
            ViewportInfo {
                native_pixels_per_point: Some(self.scale_factor),
                ..Default::default()
            },
        );
        self.egui_raw.modifiers = self.modifiers;
        // Per-frame: push the time delta so animations are smooth. This
        // measures the full frame (including present) by resetting the
        // clock here rather than after presenting.
        self.egui_raw.time = Some(self.start_time.elapsed().as_secs_f64());
        let dt = self.last_frame.elapsed().as_secs_f32().max(0.0001);
        self.last_frame = Instant::now();
        self.egui_raw.predicted_dt = dt;
        self.smoothed_dt = self.smoothed_dt * 0.9 + dt * 0.1;

        let mode = self.app.mode();
        let frame = self.frame_count;

        // Advance the active world. Paused keeps the frame frozen.
        if !mode.is_paused() {
            let runtime = match mode {
                EditorMode::Editor => Some(&mut self.runtime),
                EditorMode::Playing | EditorMode::Paused => {
                    self.play.as_mut().and_then(|manager| manager.runtime_mut())
                }
            };
            if let Some(runtime) = runtime {
                runtime.tick_with_dt(dt);
            }
        }

        let full: FullOutput = ctx.run_ui(std::mem::take(&mut self.egui_raw), |ui| {
            self.paint_editor_ui(ui, mode, frame);
        });
        self.apply_platform_output(&full.platform_output);
        for command in &full.platform_output.commands {
            if let egui::OutputCommand::CopyText(text) = command {
                self.set_clipboard_text(text.clone());
            }
        }

        // Agent tools queue side effects instead of touching the GPU or
        // mode state directly; run them now that the viewport has rendered.
        let requests = std::mem::take(&mut self.host_requests);
        for request in requests {
            self.handle_host_request(request);
        }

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

    /// Render one editor frame into the panel tree.
    fn paint_editor_ui(&mut self, ui: &mut Ui, mode: EditorMode, frame: u64) {
        // R4: drive async loads / hot reload before drawing the UI.
        self.poll_asset_events(mode);

        // Play mode hides the editor chrome: only the game viewport remains.
        if mode.is_active() {
            egui::CentralPanel::default().show_inside(ui, |ui| {
                self.paint_viewport(ui, mode);
            });
            return;
        }

        // Ctrl+Z / Ctrl+Y undo-redo (editor mode only; play mode has no
        // command history).
        if mode.is_editor() && !ui.ctx().egui_wants_keyboard_input() {
            let undo = ui
                .ctx()
                .input_mut(|i| i.consume_key(Modifiers::CTRL, EguiKey::Z));
            let redo = ui
                .ctx()
                .input_mut(|i| i.consume_key(Modifiers::CTRL, EguiKey::Y));
            if undo || redo {
                let (commands, runtime) = (&mut self.commands, self.runtime.world_mut());
                if undo {
                    commands.undo(runtime);
                }
                if redo {
                    commands.redo(runtime);
                }
            }
        }

        // Top toolbar
        egui::Panel::top("editor_top_bar").show_inside(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.heading("GearX Editor");
                ui.separator();
                let mode_label = match mode {
                    EditorMode::Editor => "EDIT",
                    EditorMode::Playing => "PLAY",
                    EditorMode::Paused => "PAUSE",
                };
                ui.colored_label(Color32::LIGHT_BLUE, mode_label);
                ui.separator();
                ui.label("Tool:");
                ui.selectable_value(&mut self.tool_mode, ToolMode::Select, "Select");
                ui.selectable_value(&mut self.tool_mode, ToolMode::Move, "Move");
                ui.separator();
                if let Some((_, config)) = &self.project {
                    ui.label(format!("Project: {}", config.name));
                    ui.separator();
                }
                if let Some(scene) = self.play_scene.as_deref() {
                    ui.label(format!("Scene: {scene}"));
                } else {
                    ui.label("Scene: <unsaved>");
                }
                ui.separator();
                let points = ui.ctx().content_rect().size();
                ui.weak(format!("{:.0}x{:.0}", points.x, points.y));
            });
        });

        // Bottom status line
        egui::Panel::bottom("editor_status_bar").show_inside(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(format!("frame={frame}"));
                ui.separator();
                ui.label(format!("fps={:.1}", 1.0 / self.smoothed_dt.max(1e-4)));
                ui.separator();
                ui.label(format!(
                    "pan ({:.1}, {:.1})  zoom {:.2}x",
                    self.viewport_state.offset.0,
                    self.viewport_state.offset.1,
                    self.viewport_state.zoom_level
                ));
                ui.separator();
                ui.label("F5: play/stop");
                ui.separator();
                ui.label("Del: delete selected");
                ui.separator();
                ui.label("Ctrl+Z/Y: undo/redo");
                ui.separator();
                ui.label("MMB: pan | Wheel: zoom");
                ui.separator();
                ui.label("Esc: quit");
            });
        });

        // Left: Agent panel (E1.10)
        egui::Panel::left("editor_agent_panel")
            .default_size(300.0)
            .min_size(240.0)
            .max_size(520.0)
            .resizable(true)
            .show_inside(ui, |ui| {
                let mut ctx = EditorContext {
                    world: self.runtime.world_mut(),
                    commands: &mut self.commands,
                    selection: &mut self.selection,
                    mode,
                    requests: &mut self.host_requests,
                };
                self.agent.render(ui, &mut ctx);
            });

        // Right: Hierarchy / Inspector / Assets
        egui::Panel::right("editor_right_panel")
            .default_size(320.0)
            .min_size(240.0)
            .max_size(560.0)
            .resizable(true)
            .show_inside(ui, |ui| {
                let mut viewer = RightTabViewer {
                    world: self.runtime.world_mut(),
                    selection: &mut self.selection,
                    assets: &mut self.asset_panel,
                    commands: &mut self.commands,
                };
                egui_dock::DockArea::new(&mut self.docking.right)
                    .id(egui::Id::new("editor_right_dock"))
                    .show_inside(ui, &mut viewer);
            });

        // Bottom: Console / Status / Log
        egui::Panel::bottom("editor_bottom_panel")
            .default_size(160.0)
            .min_size(90.0)
            .max_size(400.0)
            .resizable(true)
            .show_inside(ui, |ui| {
                egui_dock::DockArea::new(&mut self.docking.bottom)
                    .id(egui::Id::new("editor_bottom_dock"))
                    .show_inside(ui, &mut BottomTabViewer);
            });

        // Center: viewport
        egui::CentralPanel::default().show_inside(ui, |ui| {
            self.paint_viewport(ui, mode);
        });

        // Asset double-click opens a floating sub-editor (E1.11).
        if let Some(path) = self.asset_panel.open_request.take() {
            self.asset_editors.open_path(&path);
        }
        self.asset_editors.show(ui.ctx());

        if self.docking.sync_active() {
            if let Err(e) = self.docking.tabs.save(&self.tab_path) {
                warn!(target: "gearx::editor", "failed to save tab state: {e}");
            }
        }
    }

    /// Render the active world (editor or play) and paint the texture.
    fn paint_viewport(&mut self, ui: &mut Ui, mode: EditorMode) {
        let (rect, response) =
            ui.allocate_exact_size(ui.available_size(), egui::Sense::click_and_drag());

        // Pan with middle drag (primary is reserved for tools), zoom
        // with the wheel.
        if response.dragged_by(PointerButton::Middle) {
            let delta = ui.input(|i| i.pointer.delta());
            let world_per_px =
                (BASE_VIEW_HEIGHT / self.viewport_state.zoom_level) / rect.height().max(1.0);
            self.viewport_state
                .handle_drag(-delta.x * world_per_px, delta.y * world_per_px);
        }
        if response.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll.abs() > 0.0 {
                let factor = (1.0 + scroll * 0.0025).clamp(0.5, 2.0);
                self.viewport_state.handle_scroll(factor);
            }
        }

        // Scene tools and asset drops only apply to the authoring world.
        if mode.is_editor() {
            // E1.11: primary click selects, primary drag moves the selection.
            if let Some(pos) = response.hover_pos() {
                let (wx, wy) = self.viewport_state.screen_to_world(pos, rect);
                let world_pos = Vec2::new(wx, wy);
                let primary_pressed =
                    ui.input(|i| i.pointer.button_pressed(PointerButton::Primary));
                let primary_down = ui.input(|i| i.pointer.button_down(PointerButton::Primary));

                if primary_pressed {
                    match self.tool_mode {
                        ToolMode::Select => {
                            let picked = select::pick_entity(self.runtime.world(), world_pos);
                            self.selection.select(picked);
                        }
                        ToolMode::Move => {
                            if let Some(entity) = self.selection.selected() {
                                self.move_drag =
                                    move_tool::begin(self.runtime.world(), entity, world_pos);
                            }
                        }
                    }
                }
                if primary_down {
                    if let Some(drag) = self.move_drag {
                        move_tool::apply(self.runtime.world_mut(), &drag, world_pos);
                    }
                }
            }

            if ui.input(|i| i.pointer.any_released()) {
                if let Some(drag) = self.move_drag.take() {
                    if let Some(command) = move_tool::finish(self.runtime.world(), &drag) {
                        let (commands, runtime) = (&mut self.commands, self.runtime.world_mut());
                        commands.push(command, runtime);
                    }
                }
            }

            // Drop an asset dragged from the Assets tab (E1.7).
            if ui.input(|i| i.pointer.any_released()) {
                if let Some(path) = self.asset_panel.drag.take() {
                    if let Some(pos) = ui.input(|i| i.pointer.latest_pos()) {
                        if rect.contains(pos) {
                            let (x, y) = self.viewport_state.screen_to_world(pos, rect);
                            let command = SpawnEntityCommand::from_asset(&path, Vec2::new(x, y));
                            let (commands, runtime) =
                                (&mut self.commands, self.runtime.world_mut());
                            commands.push(Box::new(command), runtime);
                        }
                    }
                }
            }
        }

        let pixels_per_point = ui.ctx().pixels_per_point();
        let pixel_size = (
            (rect.width() * pixels_per_point).round().max(1.0) as u32,
            (rect.height() * pixels_per_point).round().max(1.0) as u32,
        );

        // Lazily create the offscreen target once the GPU is ready.
        if self.viewport.is_none() {
            if let (Some(device), Some(renderer)) =
                (self.device.as_ref(), self.egui_renderer.as_mut())
            {
                if let Some(cfg) = self.surface_config.as_ref() {
                    match ViewportRenderer::new(device, cfg.format, pixel_size, renderer) {
                        Ok(vp) => self.viewport = Some(vp),
                        Err(e) => warn!(target: "gearx::editor", "viewport init failed: {e}"),
                    }
                }
            }
        }

        if let (Some(device), Some(queue)) = (self.device.as_ref(), self.queue.as_ref()) {
            let runtime = match mode {
                EditorMode::Editor => Some(&mut self.runtime),
                EditorMode::Playing | EditorMode::Paused => {
                    self.play.as_mut().and_then(|manager| manager.runtime_mut())
                }
            };
            if let (Some(runtime), Some(vp), Some(renderer)) =
                (runtime, self.viewport.as_mut(), self.egui_renderer.as_mut())
            {
                vp.resize(device, pixel_size, renderer);
                vp.render(runtime, &self.viewport_state, device, queue);
            }
        }

        let painter = ui.painter();
        match &self.viewport {
            Some(vp) => {
                painter.image(
                    vp.texture_id(),
                    rect,
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    Color32::WHITE,
                );
            }
            None => {
                painter.rect_filled(rect, 0.0, Color32::from_rgb(18, 22, 30));
                painter.text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    "Viewport initializing…",
                    egui::FontId::proportional(16.0),
                    Color32::GRAY,
                );
            }
        }

        let hint = if mode.is_active() {
            format!("{:?}  |  F5: stop   Esc: back to editor", mode)
        } else {
            format!(
                "{} entities  |  MMB: pan  wheel: zoom",
                crate::engine::scene::count_user_entities(self.runtime.world())
            )
        };
        painter.text(
            rect.left_top() + EguiVec2::new(8.0, 6.0),
            egui::Align2::LEFT_TOP,
            hint,
            egui::FontId::monospace(12.0),
            Color32::from_rgb(140, 150, 170),
        );
    }
}

impl ApplicationHandler for EditorHandler {
    fn can_create_surfaces(&mut self, event_loop: &dyn ActiveEventLoop) {
        info!(target: "gearx::editor", "can_create_surfaces — creating window & GPU surface");

        // Logical size keeps the editor at a comfortable size on high-DPI
        // screens without spilling past the monitor edges.
        let window_attrs = WindowAttributes::default()
            .with_title("GearX Editor")
            .with_surface_size(LogicalSize::new(1120.0, 680.0))
            .with_min_surface_size(LogicalSize::new(640.0, 400.0));
        let window: Box<dyn Window> = event_loop
            .create_window(window_attrs)
            .expect("Failed to create editor window");

        self.scale_factor = window.scale_factor() as f32;
        let surface_size = window.surface_size();
        self.size = (surface_size.width.max(1), surface_size.height.max(1));
        enable_ime(window.as_ref());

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
            self.scale_factor,
            &mut self.ime_composing,
            &mut self.clipboard,
        );

        match event {
            WindowEvent::CloseRequested => {
                info!(target: "gearx::editor", "CloseRequested — quitting");
                self.persist_tabs();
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
                if self.app.mode().is_active() {
                    // Esc in play mode stops the game and discards the clone.
                    info!(target: "gearx::editor", "Esc — stop play");
                    self.stop_play();
                    self.app.stop();
                } else if self
                    .egui_ctx
                    .as_ref()
                    .is_some_and(|ctx| ctx.egui_wants_keyboard_input())
                {
                    // A text field has focus: Esc cancels editing there
                    // instead of quitting the editor.
                    info!(target: "gearx::editor", "Esc — text field focused, ignoring quit");
                } else {
                    info!(target: "gearx::editor", "Esc — quitting");
                    self.persist_tabs();
                    self.app.quit();
                    event_loop.exit();
                }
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
                    self.start_play();
                    self.app.play();
                }
                EditorMode::Playing => {
                    info!(target: "gearx::editor", "F5 — stop");
                    self.stop_play();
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
                self.egui_raw.screen_rect = Some(screen_rect_points(self.size, self.scale_factor));
                self.ime_cursor = None;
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
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                self.scale_factor = (scale_factor as f32).max(0.1);
                self.egui_raw.screen_rect = Some(screen_rect_points(self.size, self.scale_factor));
                if let Some(info) = self.egui_raw.viewports.get_mut(&ViewportId::ROOT) {
                    info.native_pixels_per_point = Some(self.scale_factor);
                }
                self.ime_cursor = None;
            }
            WindowEvent::RedrawRequested => {
                self.render_egui_frame();
                self.frame_count += 1;
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &dyn ActiveEventLoop) {
        // Cap the editor at ~60 FPS instead of spinning the GPU as fast as
        // the driver allows.
        const FRAME_TIME: f32 = 1.0 / 60.0;
        let elapsed = self.last_frame.elapsed().as_secs_f32();
        let wait = (FRAME_TIME - elapsed).max(0.001);
        event_loop.set_control_flow(ControlFlow::WaitUntil(
            Instant::now() + std::time::Duration::from_secs_f32(wait),
        ));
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
    scale_factor: f32,
    ime_composing: &mut bool,
    clipboard: &mut Option<arboard::Clipboard>,
) {
    let scale = scale_factor.max(0.1);
    match event {
        WindowEvent::SurfaceResized(s) => {
            raw.screen_rect = Some(screen_rect_points(
                (s.width.max(1), s.height.max(1)),
                scale_factor,
            ));
        }
        WindowEvent::CloseRequested => {
            raw.events.push(EguiEvent::WindowFocused(false));
        }
        WindowEvent::Focused(focused) => {
            raw.events.push(EguiEvent::WindowFocused(*focused));
        }
        WindowEvent::ScaleFactorChanged { .. } => {
            // The window event handler refreshes `screen_rect` with the new
            // scale factor; nothing to translate here.
        }
        WindowEvent::ModifiersChanged(m) => {
            *modifiers = winit_modifiers_to_egui(m.state());
            raw.modifiers = *modifiers;
        }
        WindowEvent::KeyboardInput { event, .. } => {
            let pressed = event.state == ElementState::Pressed;
            if pressed && !*ime_composing {
                // Printable text (this is what makes text fields work).
                if let Some(text) = event.text.as_deref() {
                    if !text.is_empty()
                        && !modifiers.ctrl
                        && !modifiers.alt
                        && !text.chars().any(char::is_control)
                    {
                        raw.events.push(EguiEvent::Text(text.to_owned()));
                    }
                }
            }
            if pressed && modifiers.command {
                // egui expects the backend to turn the clipboard shortcuts
                // into dedicated events.
                if let PhysicalKey::Code(code) = event.physical_key {
                    match code {
                        KeyCode::KeyC => raw.events.push(EguiEvent::Copy),
                        KeyCode::KeyX => raw.events.push(EguiEvent::Cut),
                        KeyCode::KeyV => {
                            if let Some(text) = read_clipboard(clipboard) {
                                raw.events.push(EguiEvent::Paste(text));
                            }
                        }
                        _ => {}
                    }
                }
            }
            if let Some(key) = winit_key_to_egui(&event.physical_key, &event.logical_key) {
                raw.events.push(EguiEvent::Key {
                    key,
                    physical_key: None,
                    pressed,
                    modifiers: *modifiers,
                    repeat: event.repeat,
                });
            }
        }
        WindowEvent::Ime(ime) => match ime {
            Ime::Enabled => {
                *ime_composing = false;
                raw.events.push(EguiEvent::Ime(egui::ImeEvent::Enabled));
            }
            Ime::Preedit(text, _) => {
                *ime_composing = !text.is_empty();
                raw.events
                    .push(EguiEvent::Ime(egui::ImeEvent::Preedit(text.clone())));
            }
            Ime::Commit(text) => {
                *ime_composing = false;
                raw.events
                    .push(EguiEvent::Ime(egui::ImeEvent::Commit(text.clone())));
            }
            Ime::Disabled => {
                *ime_composing = false;
                raw.events.push(EguiEvent::Ime(egui::ImeEvent::Disabled));
            }
            _ => {}
        },
        WindowEvent::PointerMoved { position, .. } => {
            let p = Pos2::new(position.x as f32 / scale, position.y as f32 / scale);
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
            let (unit, x, y) = match delta {
                winit::event::MouseScrollDelta::LineDelta(x, y) => {
                    (egui::MouseWheelUnit::Line, *x, *y)
                }
                winit::event::MouseScrollDelta::PixelDelta(PhysicalPosition { x, y }) => (
                    egui::MouseWheelUnit::Point,
                    *x as f32 / scale,
                    *y as f32 / scale,
                ),
            };
            raw.events.push(EguiEvent::MouseWheel {
                unit,
                delta: EguiVec2::new(x, y),
                phase: TouchPhase::Move,
                modifiers: *modifiers,
            });
        }
        _ => {}
    }
}

/// Screen size in points for the given physical size and scale factor.
fn screen_rect_points(size: (u32, u32), scale_factor: f32) -> Rect {
    let scale = scale_factor.max(0.1);
    Rect::from_min_size(
        Pos2::ZERO,
        EguiVec2::new(size.0 as f32 / scale, size.1 as f32 / scale),
    )
}

/// Read text from the OS clipboard, creating the handle on first use.
fn read_clipboard(clipboard: &mut Option<arboard::Clipboard>) -> Option<String> {
    if clipboard.is_none() {
        *clipboard = arboard::Clipboard::new().ok();
    }
    clipboard.as_mut()?.get_text().ok()
}

/// Enable IME composition (needed for Chinese/Japanese/Korean input).
fn enable_ime(window: &dyn Window) {
    let capabilities = ImeCapabilities::new().with_cursor_area();
    let data = ImeRequestData::default().with_cursor_area(
        LogicalPosition::new(0.0, 0.0).into(),
        LogicalSize::new(0.0, 0.0).into(),
    );
    let Some(request) = ImeEnableRequest::new(capabilities, data) else {
        return;
    };
    if let Err(error) = window.request_ime_update(ImeRequest::Enable(request)) {
        warn!(target: "gearx::editor", "IME enable failed: {error:?}");
    }
}

/// Translate an egui cursor icon to a winit one.
fn winit_cursor_icon(icon: EguiCursorIcon) -> winit::cursor::CursorIcon {
    use winit::cursor::CursorIcon;
    match icon {
        EguiCursorIcon::ContextMenu => CursorIcon::ContextMenu,
        EguiCursorIcon::Help => CursorIcon::Help,
        EguiCursorIcon::PointingHand => CursorIcon::Pointer,
        EguiCursorIcon::Progress => CursorIcon::Progress,
        EguiCursorIcon::Wait => CursorIcon::Wait,
        EguiCursorIcon::Cell => CursorIcon::Cell,
        EguiCursorIcon::Crosshair => CursorIcon::Crosshair,
        EguiCursorIcon::Text => CursorIcon::Text,
        EguiCursorIcon::VerticalText => CursorIcon::VerticalText,
        EguiCursorIcon::Alias => CursorIcon::Alias,
        EguiCursorIcon::Copy => CursorIcon::Copy,
        EguiCursorIcon::Move => CursorIcon::Move,
        EguiCursorIcon::NoDrop => CursorIcon::NoDrop,
        EguiCursorIcon::NotAllowed => CursorIcon::NotAllowed,
        EguiCursorIcon::Grab => CursorIcon::Grab,
        EguiCursorIcon::Grabbing => CursorIcon::Grabbing,
        EguiCursorIcon::AllScroll => CursorIcon::AllScroll,
        EguiCursorIcon::ResizeHorizontal => CursorIcon::EwResize,
        EguiCursorIcon::ResizeVertical => CursorIcon::NsResize,
        EguiCursorIcon::ResizeNeSw => CursorIcon::NeswResize,
        EguiCursorIcon::ResizeNwSe => CursorIcon::NwseResize,
        EguiCursorIcon::ResizeColumn => CursorIcon::ColResize,
        EguiCursorIcon::ResizeRow => CursorIcon::RowResize,
        EguiCursorIcon::ZoomIn => CursorIcon::ZoomIn,
        EguiCursorIcon::ZoomOut => CursorIcon::ZoomOut,
        _ => CursorIcon::Default,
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
            KeyCode::Delete => Some(EguiKey::Delete),
            KeyCode::Insert => Some(EguiKey::Insert),
            KeyCode::Home => Some(EguiKey::Home),
            KeyCode::End => Some(EguiKey::End),
            KeyCode::PageUp => Some(EguiKey::PageUp),
            KeyCode::PageDown => Some(EguiKey::PageDown),
            KeyCode::Enter | KeyCode::NumpadEnter => Some(EguiKey::Enter),
            KeyCode::Space => Some(EguiKey::Space),
            KeyCode::Minus => Some(EguiKey::Minus),
            KeyCode::Equal => Some(EguiKey::Equals),
            KeyCode::BracketLeft => Some(EguiKey::OpenBracket),
            KeyCode::BracketRight => Some(EguiKey::CloseBracket),
            KeyCode::Backslash => Some(EguiKey::Backslash),
            KeyCode::Semicolon => Some(EguiKey::Semicolon),
            KeyCode::Quote => Some(EguiKey::Quote),
            KeyCode::Comma => Some(EguiKey::Comma),
            KeyCode::Period => Some(EguiKey::Period),
            KeyCode::Slash => Some(EguiKey::Slash),
            KeyCode::Backquote => Some(EguiKey::Backtick),
            KeyCode::Digit0 | KeyCode::Numpad0 => Some(EguiKey::Num0),
            KeyCode::Digit1 | KeyCode::Numpad1 => Some(EguiKey::Num1),
            KeyCode::Digit2 | KeyCode::Numpad2 => Some(EguiKey::Num2),
            KeyCode::Digit3 | KeyCode::Numpad3 => Some(EguiKey::Num3),
            KeyCode::Digit4 | KeyCode::Numpad4 => Some(EguiKey::Num4),
            KeyCode::Digit5 | KeyCode::Numpad5 => Some(EguiKey::Num5),
            KeyCode::Digit6 | KeyCode::Numpad6 => Some(EguiKey::Num6),
            KeyCode::Digit7 | KeyCode::Numpad7 => Some(EguiKey::Num7),
            KeyCode::Digit8 | KeyCode::Numpad8 => Some(EguiKey::Num8),
            KeyCode::Digit9 | KeyCode::Numpad9 => Some(EguiKey::Num9),
            KeyCode::KeyA => Some(EguiKey::A),
            KeyCode::KeyB => Some(EguiKey::B),
            KeyCode::KeyC => Some(EguiKey::C),
            KeyCode::KeyD => Some(EguiKey::D),
            KeyCode::KeyE => Some(EguiKey::E),
            KeyCode::KeyF => Some(EguiKey::F),
            KeyCode::KeyG => Some(EguiKey::G),
            KeyCode::KeyH => Some(EguiKey::H),
            KeyCode::KeyI => Some(EguiKey::I),
            KeyCode::KeyJ => Some(EguiKey::J),
            KeyCode::KeyK => Some(EguiKey::K),
            KeyCode::KeyL => Some(EguiKey::L),
            KeyCode::KeyM => Some(EguiKey::M),
            KeyCode::KeyN => Some(EguiKey::N),
            KeyCode::KeyO => Some(EguiKey::O),
            KeyCode::KeyP => Some(EguiKey::P),
            KeyCode::KeyQ => Some(EguiKey::Q),
            KeyCode::KeyR => Some(EguiKey::R),
            KeyCode::KeyS => Some(EguiKey::S),
            KeyCode::KeyT => Some(EguiKey::T),
            KeyCode::KeyU => Some(EguiKey::U),
            KeyCode::KeyV => Some(EguiKey::V),
            KeyCode::KeyW => Some(EguiKey::W),
            KeyCode::KeyX => Some(EguiKey::X),
            KeyCode::KeyY => Some(EguiKey::Y),
            KeyCode::KeyZ => Some(EguiKey::Z),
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
            NamedKey::Delete => Some(EguiKey::Delete),
            NamedKey::Insert => Some(EguiKey::Insert),
            NamedKey::Home => Some(EguiKey::Home),
            NamedKey::End => Some(EguiKey::End),
            NamedKey::PageUp => Some(EguiKey::PageUp),
            NamedKey::PageDown => Some(EguiKey::PageDown),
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
    fn screen_rect_uses_points_at_scale() {
        let rect = screen_rect_points((1920, 1080), 2.0);
        assert_eq!(rect.width(), 960.0);
        assert_eq!(rect.height(), 540.0);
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

    #[test]
    fn key_translation_delete() {
        let key = winit_key_to_egui(
            &PhysicalKey::Code(KeyCode::Delete),
            &winit::keyboard::Key::Named(NamedKey::Delete),
        );
        assert_eq!(key, Some(EguiKey::Delete));
    }

    #[test]
    fn key_translation_undo_redo_letters() {
        let z = winit_key_to_egui(
            &PhysicalKey::Code(KeyCode::KeyZ),
            &winit::keyboard::Key::Named(NamedKey::F1),
        );
        let y = winit_key_to_egui(
            &PhysicalKey::Code(KeyCode::KeyY),
            &winit::keyboard::Key::Named(NamedKey::F1),
        );
        assert_eq!(z, Some(EguiKey::Z));
        assert_eq!(y, Some(EguiKey::Y));
    }

    #[test]
    fn editor_scene_spawns_entities() {
        let mut runtime = EngineRuntime::new();
        spawn_editor_scene(&mut runtime);
        let count = crate::engine::scene::count_user_entities(runtime.world());
        assert!(count >= 6, "expected backdrop + 5 sprites, got {count}");
        assert!(runtime.world().get_resource::<AtlasRegistry>().is_some());
    }

    #[test]
    fn startup_scene_replaces_placeholder() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("startup.ron");
        let mut source = EngineRuntime::new();
        source.world_mut().spawn((
            NameComponent("hero".into()),
            SpriteComponent::solid(Vec2::new(1.0, 2.0), Vec2::ONE, [1.0, 0.0, 0.0]),
        ));
        crate::engine::scene::save(source.world(), "startup", &path).unwrap();

        let mut runtime = EngineRuntime::new();
        spawn_editor_scene(&mut runtime);
        assert!(load_startup_scene(&mut runtime, &path));
        assert_eq!(
            crate::engine::scene::count_user_entities(runtime.world()),
            1
        );
        assert!(runtime.world().get_resource::<AtlasRegistry>().is_some());
    }

    #[test]
    fn missing_startup_scene_keeps_placeholder() {
        let mut runtime = EngineRuntime::new();
        spawn_editor_scene(&mut runtime);
        let before = crate::engine::scene::count_user_entities(runtime.world());
        assert!(!load_startup_scene(
            &mut runtime,
            Path::new("does/not/exist.ron")
        ));
        assert_eq!(
            crate::engine::scene::count_user_entities(runtime.world()),
            before
        );
    }

    #[test]
    fn project_asset_root_prefers_configured_dir() {
        let tmp = tempfile::tempdir().unwrap();
        let project = Some((tmp.path().to_path_buf(), ProjectConfig::default()));

        assert_eq!(
            project_asset_root(project.as_ref(), Path::new("cwd")),
            tmp.path().join("assets")
        );
        assert_eq!(
            project_asset_root(None, Path::new("cwd")),
            Path::new("cwd").join("assets")
        );
    }

    #[test]
    fn resolve_scene_arg_uses_project_scenes() {
        let tmp = tempfile::tempdir().unwrap();
        let project = Some((tmp.path().to_path_buf(), ProjectConfig::default()));

        assert_eq!(
            resolve_scene_arg(project.as_ref(), "main.ron"),
            tmp.path().join("scenes").join("main.ron")
        );
        assert_eq!(resolve_scene_arg(None, "foo.ron"), PathBuf::from("foo.ron"));
    }

    #[test]
    fn reload_scene_replaces_world_and_clears_history() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("main.ron");
        let mut source = EngineRuntime::new();
        source.world_mut().spawn(NameComponent("hero".into()));
        source.world_mut().spawn(NameComponent("enemy".into()));
        crate::engine::scene::save(source.world(), "main", &path).unwrap();

        let mut runtime = EngineRuntime::new();
        spawn_editor_scene(&mut runtime);
        let mut commands = CommandStack::new();
        let mut selection = SelectionResource::new();
        commands.push(
            Box::new(SpawnEntityCommand::new("temp", Vec2::ZERO, [1.0, 1.0, 1.0])),
            runtime.world_mut(),
        );
        assert!(commands.can_undo());

        assert!(reload_scene(
            runtime.world_mut(),
            &mut commands,
            &mut selection,
            &path
        ));
        assert_eq!(
            crate::engine::scene::count_user_entities(runtime.world()),
            2
        );
        assert!(!commands.can_undo());
        assert!(selection.selected().is_none());
    }
}
