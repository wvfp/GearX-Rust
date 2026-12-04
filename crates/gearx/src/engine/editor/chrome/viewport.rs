//! E1.4 — viewport: editor camera state + offscreen render target.
//!
//! The viewport renders the editor world into an offscreen [`ViewportTarget`]
//! through the R2 instanced sprite path, then hands the texture to egui.
//! Pan / zoom only move the editor camera; the world is untouched.

use anyhow::Result;
use glam::Vec3;

use crate::engine::camera::OrthographicCamera;
use crate::engine::editor::agent::screenshot::{padded_row_bytes, unpad_convert, PixelLayout};
use crate::engine::render::{
    collect_sprites, render_sprites, AtlasRegistry, SpritePipeline, ViewportTarget,
};
use crate::engine::runtime::EngineRuntime;

/// World-space height visible at zoom `1.0` (the camera's full height).
pub const BASE_VIEW_HEIGHT: f32 = 10.0;

/// Editor camera state for the viewport.
#[derive(Debug, Clone)]
pub struct ViewportState {
    /// Camera centre in world space.
    pub offset: (f32, f32),
    /// Zoom multiplier, clamped to `[MIN_ZOOM, MAX_ZOOM]`.
    pub zoom_level: f32,
}

impl ViewportState {
    pub const MIN_ZOOM: f32 = 0.1;
    pub const MAX_ZOOM: f32 = 10.0;

    pub fn new() -> Self {
        Self {
            offset: (0.0, 0.0),
            zoom_level: 1.0,
        }
    }

    /// Move the camera by a world-space delta.
    pub fn pan(&mut self, dx: f32, dy: f32) {
        self.offset.0 += dx;
        self.offset.1 += dy;
    }

    /// Multiply the zoom level, clamping to the supported range.
    pub fn zoom(&mut self, factor: f32) {
        self.zoom_level = (self.zoom_level * factor).clamp(Self::MIN_ZOOM, Self::MAX_ZOOM);
    }

    /// Pan from a pointer drag. `dx` / `dy` are already in world units.
    pub fn handle_drag(&mut self, dx: f32, dy: f32) {
        self.pan(dx, dy);
    }

    /// Zoom from a scroll factor (`1.0` keeps the current zoom).
    pub fn handle_scroll(&mut self, factor: f32) {
        self.zoom(factor);
    }

    /// Orthographic camera matching this view state.
    pub fn camera(&self, aspect: f32) -> OrthographicCamera {
        let height = BASE_VIEW_HEIGHT / self.zoom_level;
        OrthographicCamera::new(
            Vec3::new(self.offset.0, self.offset.1, 10.0),
            Vec3::new(self.offset.0, self.offset.1, 0.0),
            height,
            aspect.max(0.0001),
        )
    }

    /// Map an egui position inside `rect` to world coordinates.
    ///
    /// Used for drop-to-spawn (E1.7) and future viewport picking.
    pub fn screen_to_world(&self, pos: egui::Pos2, rect: egui::Rect) -> (f32, f32) {
        let view_height = BASE_VIEW_HEIGHT / self.zoom_level;
        let view_width = view_height * (rect.width() / rect.height().max(1.0));
        let nx = (pos.x - rect.center().x) / rect.width().max(1.0);
        let ny = (pos.y - rect.center().y) / rect.height().max(1.0);
        (
            self.offset.0 + nx * view_width,
            self.offset.1 - ny * view_height,
        )
    }
}

impl Default for ViewportState {
    fn default() -> Self {
        Self::new()
    }
}

/// Offscreen render target plus the 2D sprite pipeline used by the viewport.
pub struct ViewportRenderer {
    pipeline: SpritePipeline,
    target: ViewportTarget,
    texture_id: egui::TextureId,
}

impl ViewportRenderer {
    pub fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        size: (u32, u32),
        egui_renderer: &mut egui_wgpu::Renderer,
    ) -> Result<Self> {
        let pipeline = SpritePipeline::new(
            device,
            format,
            include_str!("../../../../../../shaders/sprite.wgsl"),
            None,
        )?;
        let target = ViewportTarget::new(device, size, format);
        let texture_id =
            egui_renderer.register_native_texture(device, &target.view, wgpu::FilterMode::Linear);
        Ok(Self {
            pipeline,
            target,
            texture_id,
        })
    }

    pub fn texture_id(&self) -> egui::TextureId {
        self.texture_id
    }

    pub fn target_size(&self) -> (u32, u32) {
        self.target.size
    }

    /// Reallocate the offscreen texture and re-register it with egui.
    pub fn resize(
        &mut self,
        device: &wgpu::Device,
        size: (u32, u32),
        egui_renderer: &mut egui_wgpu::Renderer,
    ) {
        if size.0 == 0 || size.1 == 0 || size == self.target.size {
            return;
        }
        let old = self.texture_id;
        self.target.resize(device, size);
        self.texture_id = egui_renderer.register_native_texture(
            device,
            &self.target.view,
            wgpu::FilterMode::Linear,
        );
        egui_renderer.free_texture(&old);
    }

    /// Copy the last rendered viewport back to CPU memory as RGBA8.
    ///
    /// Used by `take_screenshot`; the target texture already has
    /// `COPY_SRC` enabled.
    pub fn read_pixels(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> Result<(Vec<u8>, (u32, u32))> {
        let (width, height) = self.target.size;
        let layout = match self.target.format {
            wgpu::TextureFormat::Rgba8Unorm | wgpu::TextureFormat::Rgba8UnormSrgb => {
                PixelLayout::Rgba8
            }
            wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb => {
                PixelLayout::Bgra8
            }
            other => {
                anyhow::bail!("unsupported viewport format for screenshot: {other:?}");
            }
        };

        let padded_row = padded_row_bytes(width, 4);
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("screenshot_readback"),
            size: padded_row as u64 * height as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("screenshot_encoder"),
        });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &self.target.texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_row),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        queue.submit(std::iter::once(encoder.finish()));

        let slice = buffer.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = tx.send(result);
        });
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|error| anyhow::anyhow!("device poll failed: {error}"))?;
        rx.recv()
            .map_err(|_| anyhow::anyhow!("screenshot readback channel closed"))?
            .map_err(|error| anyhow::anyhow!("map_async failed: {error}"))?;

        let data = {
            let view = slice.get_mapped_range();
            view.to_vec()
        };
        buffer.unmap();

        Ok((
            unpad_convert(&data, width, height, padded_row, layout),
            (width, height),
        ))
    }

    /// Render the runtime world into the offscreen target.
    pub fn render(
        &mut self,
        runtime: &mut EngineRuntime,
        state: &ViewportState,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) {
        let camera = state.camera(self.target.aspect_ratio());
        let sprites = collect_sprites(runtime.world_mut());
        let Some(atlas) = runtime.world().get_resource::<AtlasRegistry>() else {
            return;
        };

        self.pipeline.prepare_atlases(device, queue, atlas);

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("Editor Viewport Encoder"),
        });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Editor Viewport Pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.target.view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.05,
                            g: 0.06,
                            b: 0.09,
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
            render_sprites(&sprites, &camera, queue, &mut pass, &self.pipeline, atlas);
        }
        queue.submit(std::iter::once(encoder.finish()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn viewport_pan_changes_offset() {
        let mut v = ViewportState::new();
        v.pan(10.0, 20.0);
        assert_eq!(v.offset, (10.0, 20.0));
    }

    #[test]
    fn viewport_zoom_clamps_to_range() {
        let mut v = ViewportState::new();
        v.zoom(100.0);
        assert!(v.zoom_level <= ViewportState::MAX_ZOOM);
        v.zoom(-100.0);
        assert!(v.zoom_level >= ViewportState::MIN_ZOOM);
    }

    #[test]
    fn viewport_responds_to_mouse_drag() {
        let mut v = ViewportState::new();
        v.handle_drag(50.0, -30.0);
        assert_eq!(v.offset, (50.0, -30.0));
    }

    #[test]
    fn viewport_responds_to_scroll_zoom() {
        let mut v = ViewportState::new();
        v.handle_scroll(1.2);
        assert!((v.zoom_level - 1.2).abs() < 0.01);
    }

    #[test]
    fn camera_height_tracks_zoom() {
        let mut v = ViewportState::new();
        let default_height = {
            let cam = v.camera(1.0);
            cam.top - cam.bottom
        };
        v.zoom(2.0);
        let zoomed_height = {
            let cam = v.camera(1.0);
            cam.top - cam.bottom
        };
        assert!((default_height - BASE_VIEW_HEIGHT).abs() < 1e-5);
        assert!((zoomed_height - BASE_VIEW_HEIGHT / 2.0).abs() < 1e-5);
    }

    #[test]
    fn screen_center_maps_to_camera_offset() {
        let mut v = ViewportState::new();
        v.pan(-3.0, 2.0);
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 400.0));
        let (x, y) = v.screen_to_world(rect.center(), rect);
        assert!((x - -3.0).abs() < 1e-5);
        assert!((y - 2.0).abs() < 1e-5);

        let (tx, ty) = v.screen_to_world(rect.left_top(), rect);
        assert!(tx < x);
        assert!(ty > y); // egui y grows down, world y grows up
    }
}
