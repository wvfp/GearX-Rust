use anyhow::Result;
use tracing::info;
use wgpu::{Adapter, Device, Instance, Queue, Surface, SurfaceConfiguration};

/// Offscreen colour target for viewport rendering.
///
/// Ownership is explicit (no `Arc`): the editor / runtime keeps one
/// `ViewportTarget` per view and calls [`ViewportTarget::resize`] when
/// the pane size changes.
pub struct ViewportTarget {
    pub texture: wgpu::Texture,
    pub view: wgpu::TextureView,
    pub size: (u32, u32),
    pub format: wgpu::TextureFormat,
}

impl ViewportTarget {
    pub fn new(device: &Device, size: (u32, u32), format: wgpu::TextureFormat) -> Self {
        let (width, height) = (size.0.max(1), size.1.max(1));
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("viewport_target"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        Self {
            texture,
            view,
            size: (width, height),
            format,
        }
    }

    /// Recreate the texture when the viewport pane changes size.
    pub fn resize(&mut self, device: &Device, size: (u32, u32)) {
        let (width, height) = (size.0.max(1), size.1.max(1));
        if (width, height) == self.size {
            return;
        }
        *self = Self::new(device, (width, height), self.format);
    }

    pub fn aspect_ratio(&self) -> f32 {
        self.size.0 as f32 / self.size.1.max(1) as f32
    }
}
use winit::raw_window_handle::{HasDisplayHandle, HasWindowHandle};
use winit::window::Window;

pub struct RenderBackend {
    pub instance: Instance,
    pub surface: Surface<'static>,
    pub adapter: Adapter,
    pub device: Device,
    pub queue: Queue,
    pub surface_config: SurfaceConfiguration,
    pub size: (u32, u32),
    pub adapter_name: String,
    /// M2.6: tracks the engine-side fullscreen intent. v0.1 is a stub:
    /// [`Self::toggle_fullscreen`] flips the flag and emits a
    /// tracing warning; the real winit `Window::set_fullscreen()` call
    /// is wired in v0.1b.
    pub fullscreen: bool,
}

impl RenderBackend {
    pub fn new(window: &dyn Window, size: (u32, u32)) -> Result<Self> {
        let instance = Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());

        let raw_handle = window.window_handle()?;
        let display_handle = window.display_handle()?;

        // SAFETY:
        // - The raw window handle is obtained from a live winit::window::Window
        // - The window outlives the surface
        let surface = unsafe {
            instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
                raw_window_handle: *raw_handle.as_ref(),
                raw_display_handle: Some(*display_handle.as_ref()),
            })
        }?;

        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
        }))?;

        let adapter_info = adapter.get_info();
        info!(
            target: "gearx::render",
            "Selected GPU: {} ({:?})",
            adapter_info.name,
            adapter_info.backend
        );

        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
                label: Some("GearX Device"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::default(),
                memory_hints: wgpu::MemoryHints::MemoryUsage,
                experimental_features: wgpu::ExperimentalFeatures::default(),
                trace: wgpu::Trace::Off,
            }))?;

        let surface_caps = surface.get_capabilities(&adapter);
        let surface_format = surface_caps
            .formats
            .iter()
            .find(|f| f.is_srgb())
            .copied()
            .unwrap_or(surface_caps.formats[0]);

        let present_mode = {
            let caps = &surface_caps;
            if caps.present_modes.contains(&wgpu::PresentMode::Fifo) {
                wgpu::PresentMode::Fifo
            } else if caps.present_modes.contains(&wgpu::PresentMode::Mailbox) {
                wgpu::PresentMode::Mailbox
            } else if caps.present_modes.contains(&wgpu::PresentMode::Immediate) {
                wgpu::PresentMode::Immediate
            } else {
                wgpu::PresentMode::Fifo
            }
        };

        let surface_config = SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: surface_format,
            width: size.0,
            height: size.1,
            present_mode,
            alpha_mode: wgpu::CompositeAlphaMode::Opaque,
            view_formats: vec![],
            desired_maximum_frame_latency: 1,
        };
        surface.configure(&device, &surface_config);

        info!(
            target: "gearx::render",
            "Renderer initialized: {:?} (format: {:?}, {}x{})",
            adapter_info.backend,
            surface_format,
            size.0,
            size.1
        );

        Ok(Self {
            instance,
            surface,
            adapter,
            device,
            queue,
            surface_config,
            size,
            adapter_name: adapter_info.name.to_string(),
            fullscreen: false,
        })
    }

    pub fn begin_frame(
        &self,
    ) -> Result<(
        wgpu::SurfaceTexture,
        wgpu::CommandEncoder,
        wgpu::TextureView,
    )> {
        let surface_texture = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame) => frame,
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                return Err(anyhow::anyhow!("Surface timeout or occluded"));
            }
            wgpu::CurrentSurfaceTexture::Outdated => {
                self.surface.configure(&self.device, &self.surface_config);
                return Err(anyhow::anyhow!("Surface outdated"));
            }
            wgpu::CurrentSurfaceTexture::Suboptimal(frame) => {
                // Reconfigure and use the frame
                self.surface.configure(&self.device, &self.surface_config);
                frame
            }
            wgpu::CurrentSurfaceTexture::Lost => {
                return Err(anyhow::anyhow!("Surface lost"));
            }
            wgpu::CurrentSurfaceTexture::Validation => {
                return Err(anyhow::anyhow!("Surface validation error"));
            }
        };
        let view = surface_texture
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Frame Encoder"),
            });

        Ok((surface_texture, encoder, view))
    }

    pub fn end_frame(&self, surface_texture: wgpu::SurfaceTexture, encoder: wgpu::CommandEncoder) {
        let command_buffer = encoder.finish();
        self.queue.submit(Some(command_buffer));
        surface_texture.present();
    }

    pub fn resize(&mut self, new_size: (u32, u32)) {
        if new_size.0 == 0 || new_size.1 == 0 {
            tracing::warn!(target: "gearx::render", "Ignoring resize to zero dimensions");
            return;
        }

        if new_size == self.size {
            return;
        }

        self.size = new_size;
        self.surface_config.width = new_size.0;
        self.surface_config.height = new_size.1;
        self.surface.configure(&self.device, &self.surface_config);

        info!(
            target: "gearx::render",
            "Surface reconfigured: {}x{}",
            new_size.0,
            new_size.1
        );
    }

    /// M2.6: flip the fullscreen flag. v0.1 is a stub — the real
    /// `Window::set_fullscreen(Some(Fullscreen::Borderless))` call
    /// requires owning a handle to the winit window, which the
    /// `RenderBackend` deliberately doesn't keep (lifetime-of-borrow
    /// constraint). v0.1b wires the call via an internal callback.
    /// For now the flag is exposed so the engine has a stable,
    /// observable API.
    pub fn toggle_fullscreen(&mut self) {
        self.fullscreen = !self.fullscreen;
        tracing::warn!(
            target: "gearx::render",
            "fullscreen toggle is a v0.1 stub; backend state flipped to {} but no actual window mode change",
            self.fullscreen
        );
    }
}
