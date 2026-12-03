//! 2D sprite rendering pipeline (R2: instanced + textured).
//!
//! One [`SpritePipeline`] is shared by every sprite in the world:
//! - a shared unit-quad vertex/index buffer;
//! - a camera uniform rewritten once per frame;
//! - one preallocated instance buffer, rewritten per atlas batch;
//! - one bind group per atlas (cached), each carrying the camera
//!   uniform + atlas texture + sampler.
//!
//! Solid sprites sample a 1×1 white texture, so both variants use the
//! exact same pipeline and instance layout.
//!
//! Cost: `n` sprites in `b` atlas buckets = `b` `write_buffer` calls
//! plus `b` draw calls (instead of one draw + one uniform write per
//! sprite in v0.1).

use std::cell::RefCell;
use std::collections::HashMap;

use anyhow::Result;
use glam::Mat4;

use crate::engine::render::atlas::{AtlasId, AtlasRegistry};
use crate::engine::render::batcher::{GpuSpriteInstance, SpriteBatch};
use crate::engine::render::buffer::{IndexBuffer, UniformBuffer, VertexBuffer};

/// Maximum instances uploaded per draw. Larger batches are split.
pub const INSTANCE_BUFFER_CAPACITY: usize = 8192;

#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct SpriteVertex {
    pub quad_pos: [f32; 2],
}

pub const SPRITE_QUAD_VERTICES: [SpriteVertex; 4] = [
    SpriteVertex {
        quad_pos: [-0.5, -0.5],
    },
    SpriteVertex {
        quad_pos: [0.5, -0.5],
    },
    SpriteVertex {
        quad_pos: [0.5, 0.5],
    },
    SpriteVertex {
        quad_pos: [-0.5, 0.5],
    },
];

pub const SPRITE_QUAD_INDICES: [u32; 6] = [0, 1, 2, 0, 2, 3];

#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct SpriteCameraUniforms {
    pub view: [[f32; 4]; 4],
    pub projection: [[f32; 4]; 4],
}

pub struct SpritePipeline {
    vertex_buffer: VertexBuffer<SpriteVertex>,
    index_buffer: IndexBuffer,
    camera_uniform: UniformBuffer<SpriteCameraUniforms>,
    instance_buffer: wgpu::Buffer,
    bind_group_layout: wgpu::BindGroupLayout,
    white_texture: wgpu::Texture,
    white_bind_group: wgpu::BindGroup,
    white_initialized: std::cell::Cell<bool>,
    atlas_bind_groups: RefCell<HashMap<AtlasId, wgpu::BindGroup>>,
    sampler: wgpu::Sampler,
    pipeline: wgpu::RenderPipeline,
}

impl SpritePipeline {
    pub fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        shader_src: &str,
        depth_format: Option<wgpu::TextureFormat>,
    ) -> Result<Self> {
        let vertex_buffer = VertexBuffer::new(device, "sprite_quad_vbuf", &SPRITE_QUAD_VERTICES);
        let index_buffer = IndexBuffer::new(device, "sprite_quad_ibuf", &SPRITE_QUAD_INDICES);

        let camera_uniform = UniformBuffer::new(
            device,
            "sprite_camera_ubo",
            &SpriteCameraUniforms {
                view: Mat4::IDENTITY.to_cols_array_2d(),
                projection: Mat4::IDENTITY.to_cols_array_2d(),
            },
        );

        let instance_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sprite_instance_buffer"),
            size: (INSTANCE_BUFFER_CAPACITY * std::mem::size_of::<GpuSpriteInstance>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("sprite_sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            ..Default::default()
        });

        // 1x1 white texture for solid sprites.
        let white_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("sprite_white_texture"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let white_view = white_texture.create_view(&wgpu::TextureViewDescriptor::default());

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("sprite_bind_group_layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let make_bind_group = |label: &str, view: &wgpu::TextureView, sampler: &wgpu::Sampler| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(label),
                layout: &bind_group_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: camera_uniform.binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(sampler),
                    },
                ],
            })
        };
        let white_bind_group = make_bind_group("sprite_white_bind_group", &white_view, &sampler);

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("sprite_shader"),
            source: wgpu::ShaderSource::Wgsl(shader_src.into()),
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("sprite_pipeline_layout"),
            bind_group_layouts: &[Some(&bind_group_layout)],
            immediate_size: 0,
        });

        let vertex_layout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<SpriteVertex>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![0 => Float32x2],
        };
        let instance_layout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<GpuSpriteInstance>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &wgpu::vertex_attr_array![
                1 => Float32x4, // model col 0
                2 => Float32x4, // model col 1
                3 => Float32x4, // model col 2
                4 => Float32x4, // model col 3
                5 => Float32x4, // uv rect
                6 => Float32x4, // color
                7 => Float32x2, // flip
            ],
        };

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("sprite_pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[vertex_layout, instance_layout],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: None,
                polygon_mode: wgpu::PolygonMode::Fill,
                unclipped_depth: false,
                conservative: false,
            },
            depth_stencil: depth_format.map(|format| wgpu::DepthStencilState {
                format,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState {
                count: 1,
                mask: !0,
                alpha_to_coverage_enabled: false,
            },
            multiview_mask: None,
            cache: None,
        });

        Ok(Self {
            vertex_buffer,
            index_buffer,
            camera_uniform,
            instance_buffer,
            bind_group_layout,
            white_texture,
            white_bind_group,
            white_initialized: std::cell::Cell::new(false),
            atlas_bind_groups: RefCell::new(HashMap::new()),
            sampler,
            pipeline,
        })
    }

    pub fn update_camera(&self, queue: &wgpu::Queue, view: Mat4, projection: Mat4) {
        self.camera_uniform.update(
            queue,
            &SpriteCameraUniforms {
                view: view.to_cols_array_2d(),
                projection: projection.to_cols_array_2d(),
            },
        );
    }

    /// Upload the 1×1 white pixel (once) and create (and cache) a
    /// bind group per registered atlas that has GPU views.
    pub fn prepare_atlases(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        registry: &AtlasRegistry,
    ) {
        if !self.white_initialized.get() {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &self.white_texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &[255, 255, 255, 255],
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(4),
                    rows_per_image: Some(1),
                },
                wgpu::Extent3d {
                    width: 1,
                    height: 1,
                    depth_or_array_layers: 1,
                },
            );
            self.white_initialized.set(true);
        }

        let mut cache = self.atlas_bind_groups.borrow_mut();
        for (id, atlas) in &registry.atlases {
            if cache.contains_key(id) {
                continue;
            }
            let Some(view) = atlas.view.as_ref() else {
                continue;
            };
            let sampler = atlas.sampler.as_ref().unwrap_or(&self.sampler);
            let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("sprite_atlas_bind_group"),
                layout: &self.bind_group_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: self.camera_uniform.binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(sampler),
                    },
                ],
            });
            cache.insert(*id, bind_group);
        }
    }

    /// Bind the pipeline and shared buffers to `pass`.
    pub fn bind(&self, pass: &mut wgpu::RenderPass) {
        pass.set_pipeline(&self.pipeline);
        pass.set_vertex_buffer(0, self.vertex_buffer.slice());
        pass.set_vertex_buffer(1, self.instance_buffer.slice(..));
        pass.set_index_buffer(self.index_buffer.slice(), wgpu::IndexFormat::Uint32);
    }

    /// Draw one atlas bucket. Batches larger than the instance buffer
    /// are split into multiple draws.
    pub fn draw_batch(
        &self,
        queue: &wgpu::Queue,
        pass: &mut wgpu::RenderPass,
        batch: &SpriteBatch,
    ) {
        let cache = self.atlas_bind_groups.borrow();
        let bind_group = match batch.atlas_id {
            None => &self.white_bind_group,
            Some(id) => match cache.get(&id) {
                Some(group) => group,
                None => {
                    tracing::debug!(
                        target: "gearx::render",
                        "no GPU atlas for {:?}; skipping batch",
                        id
                    );
                    return;
                }
            },
        };

        pass.set_bind_group(0, bind_group, &[]);
        for chunk in batch.instances.chunks(INSTANCE_BUFFER_CAPACITY) {
            queue.write_buffer(&self.instance_buffer, 0, bytemuck::cast_slice(chunk));
            pass.draw_indexed(0..6, 0, 0..chunk.len() as u32);
        }
    }

    /// Draw every batch. The pass must already be active.
    pub fn draw_batches(
        &self,
        queue: &wgpu::Queue,
        pass: &mut wgpu::RenderPass,
        batches: &[SpriteBatch],
    ) {
        self.bind(pass);
        for batch in batches {
            self.draw_batch(queue, pass, batch);
        }
    }
}
