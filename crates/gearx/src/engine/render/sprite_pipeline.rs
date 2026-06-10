//! 2D sprite rendering pipeline.
//!
//! One [`SpritePipeline`] is created per surface / context and is
//! shared by every sprite in the world. The pipeline owns:
//! - a **shared quad mesh** (4 vertices / 6 indices), so each
//!   sprite's only per-draw upload is the sprite uniform.
//! - a camera uniform (rewritten when the camera moves).
//! - a sprite uniform (rewritten per sprite, per frame).
//!
//! ## Coordinate system
//!
//! The sprite shader takes a world-space `model` matrix and a
//! camera `view * projection` pair. With an
//! [`OrthographicCamera`](crate::engine::camera::OrthographicCamera),
//! `view` is a translation and `projection` is a left/right/
//! bottom/top frustum. y-axis points up by convention.
//!
//! ## Per-frame cost
//!
//! `n` sprites in the world = `n` uniform-buffer writes + `n`
//! draw calls. v0.1 deliberately skips instanced rendering and a
//! texture atlas — those are v0.2 concerns.

use anyhow::Result;
use glam::Mat4;

use crate::engine::render::buffer::{IndexBuffer, UniformBuffer, VertexBuffer};

/// Per-vertex data for the shared unit quad (corners at ±0.5).
///
/// `SpriteVertex` only carries a `vec2` because the 2D world-space
/// position is composed in the vertex shader from `sprite.model`.
#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct SpriteVertex {
    pub quad_pos: [f32; 2],
}

pub const SPRITE_QUAD_VERTICES: [SpriteVertex; 4] = [
    SpriteVertex { quad_pos: [-0.5, -0.5] }, // bottom-left
    SpriteVertex { quad_pos: [ 0.5, -0.5] }, // bottom-right
    SpriteVertex { quad_pos: [ 0.5,  0.5] }, // top-right
    SpriteVertex { quad_pos: [-0.5,  0.5] }, // top-left
];

pub const SPRITE_QUAD_INDICES: [u32; 6] = [
    0, 1, 2, // first triangle
    0, 2, 3, // second triangle
];

/// Camera-side uniform. Mirrors `OrthographicCamera` /
/// `PerspectiveCamera` view + projection.
#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct SpriteCameraUniforms {
    pub view: [[f32; 4]; 4],
    pub projection: [[f32; 4]; 4],
}

/// Sprite-side uniform. Rewritten before every draw call.
#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct SpriteInstanceUniforms {
    pub model: [[f32; 4]; 4],
    pub color: [f32; 4],
}

/// Compiled sprite pipeline + all GPU resources. Drop this to
/// release the buffers.
pub struct SpritePipeline {
    vertex_buffer: VertexBuffer<SpriteVertex>,
    index_buffer: IndexBuffer,
    camera_uniform: UniformBuffer<SpriteCameraUniforms>,
    sprite_uniform: UniformBuffer<SpriteInstanceUniforms>,
    bind_group: wgpu::BindGroup,
    pipeline: wgpu::RenderPipeline,
}

impl SpritePipeline {
    pub fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        shader_src: &str,
        depth_format: Option<wgpu::TextureFormat>,
    ) -> Result<Self> {
        // Shared quad
        let vertex_buffer = VertexBuffer::new(device, "sprite_quad_vbuf", &SPRITE_QUAD_VERTICES);
        let index_buffer = IndexBuffer::new(device, "sprite_quad_ibuf", &SPRITE_QUAD_INDICES);

        // Uniforms
        let camera_uniform = UniformBuffer::new(
            device,
            "sprite_camera_ubo",
            &SpriteCameraUniforms {
                view: Mat4::IDENTITY.to_cols_array_2d(),
                projection: Mat4::IDENTITY.to_cols_array_2d(),
            },
        );
        let sprite_uniform = UniformBuffer::new(
            device,
            "sprite_ubo",
            &SpriteInstanceUniforms {
                model: Mat4::IDENTITY.to_cols_array_2d(),
                color: [1.0; 4],
            },
        );

        // Bind group layout: camera @ 0, sprite @ 1
        let bind_group_layout = device.create_bind_group_layout(
            &wgpu::BindGroupLayoutDescriptor {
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
                        visibility: wgpu::ShaderStages::VERTEX,
                        ty: wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Uniform,
                            has_dynamic_offset: false,
                            min_binding_size: None,
                        },
                        count: None,
                    },
                ],
            },
        );

        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("sprite_bind_group"),
            layout: &bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: camera_uniform.binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: sprite_uniform.binding(),
                },
            ],
        });

        // Shader
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("sprite_shader"),
            source: wgpu::ShaderSource::Wgsl(shader_src.into()),
        });

        // Pipeline layout - wgpu 29 uses &[Option<&BindGroupLayout>]
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("sprite_pipeline_layout"),
            bind_group_layouts: &[Some(&bind_group_layout)],
            immediate_size: 0,
        });

        // Vertex layout: vec2 quad_pos at @location(0)
        let vertex_layout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<SpriteVertex>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![0 => Float32x2],
        };

        // Pipeline
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("sprite_pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[vertex_layout],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    // Alpha blending so `color.a < 1.0` actually fades
                    // (solid sprites in v0.1 always have a = 1.0; v0.2
                    // sprite sheets with per-pixel alpha will exercise
                    // this).
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                // 2D quads: no face culling (front/back both visible
                // depending on the CCW winding of the unit quad).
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
            sprite_uniform,
            bind_group,
            pipeline,
        })
    }

    /// Update the camera-side uniform. Call once per frame (or
    /// whenever the camera moves / resizes).
    pub fn update_camera(&self, queue: &wgpu::Queue, view: Mat4, projection: Mat4) {
        self.camera_uniform.update(
            queue,
            &SpriteCameraUniforms {
                view: view.to_cols_array_2d(),
                projection: projection.to_cols_array_2d(),
            },
        );
    }

    /// Update the sprite-side uniform. Call once per draw.
    pub fn update_sprite(&self, queue: &wgpu::Queue, model: Mat4, color: [f32; 4]) {
        self.sprite_uniform.update(
            queue,
            &SpriteInstanceUniforms {
                model: model.to_cols_array_2d(),
                color,
            },
        );
    }

    /// Set up the render pass for a single sprite draw.
    ///
    /// Call [`Self::update_sprite`] first, then pass the active
    /// `&mut wgpu::RenderPass` here.
    pub fn draw(&self, pass: &mut wgpu::RenderPass) {
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bind_group, &[]);
        pass.set_vertex_buffer(0, self.vertex_buffer.slice());
        pass.set_index_buffer(self.index_buffer.slice(), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(0..6, 0, 0..1);
    }
}
