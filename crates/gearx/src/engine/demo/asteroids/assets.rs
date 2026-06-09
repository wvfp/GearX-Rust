//! GPU resources for the Asteroids demo.
//!
//! One shared `vertex_buffer` + `index_buffer` (the procedural triangle
//! is uploaded once), one shared `pipeline` and `bind_group`, and one
//! per-frame `uniform_buffer` slot rewritten for every drawn entity.

use anyhow::Result;
use wgpu::util::DeviceExt;

use crate::engine::render::{BindGroupBuilder, DepthTexture, PipelineBuilder, Texture};

/// Procedural triangle vertex (matches `shaders/triangle.wgsl`).
#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct AsteroidVertex {
    pub position: [f32; 3],
    pub color: [f32; 3],
    pub tex_coord: [f32; 2],
}

/// Vertex layout for the procedural asteroid. v0.1 uses a single
/// orange-ish triangle for all entities (player + asteroids).
const TRIANGLE_VERTS: &[AsteroidVertex] = &[
    AsteroidVertex {
        position: [-0.5, -0.5, 0.0],
        color: [1.0, 0.5, 0.0],
        tex_coord: [0.0, 0.0],
    },
    AsteroidVertex {
        position: [0.5, -0.5, 0.0],
        color: [1.0, 0.5, 0.0],
        tex_coord: [1.0, 0.0],
    },
    AsteroidVertex {
        position: [0.0, 0.5, 0.0],
        color: [1.0, 0.5, 0.0],
        tex_coord: [0.5, 1.0],
    },
];
const TRIANGLE_INDICES: &[u32] = &[0, 1, 2];

const ATTRIBUTES: &[wgpu::VertexAttribute] = &[
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Float32x3,
        offset: 0,
        shader_location: 0,
    },
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Float32x3,
        offset: std::mem::size_of::<[f32; 3]>() as wgpu::BufferAddress,
        shader_location: 1,
    },
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Float32x2,
        offset: (std::mem::size_of::<[f32; 3]>() * 2) as wgpu::BufferAddress,
        shader_location: 2,
    },
];

/// Uniform block matching `shaders/triangle.wgsl::Uniforms`.
#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct AsteroidUniform {
    pub model: [[f32; 4]; 4],
    pub view: [[f32; 4]; 4],
    pub projection: [[f32; 4]; 4],
}

/// All GPU resources needed to render the Asteroids demo.
///
/// `uniform_buffer` is rewritten every draw call (one per entity);
/// everything else is created once and reused.
pub struct AsteroidAssets {
    pub vertex_buffer: wgpu::Buffer,
    pub index_buffer: wgpu::Buffer,
    pub uniform_buffer: wgpu::Buffer,
    pub bind_group: wgpu::BindGroup,
    pub pipeline: wgpu::RenderPipeline,
    pub depth_texture: DepthTexture,
    #[allow(dead_code)]
    pub texture: Texture,
}

/// Upload the procedural triangle, build the render pipeline, and create
/// the bind group. The returned assets are ready for `render_frame`.
pub fn build_assets(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    surface_format: wgpu::TextureFormat,
    surface_size: (u32, u32),
    shader_src: &str,
) -> Result<AsteroidAssets> {
    let vbuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("asteroid_vbuf"),
        contents: bytemuck::cast_slice(TRIANGLE_VERTS),
        usage: wgpu::BufferUsages::VERTEX,
    });
    let ibuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("asteroid_ibuf"),
        contents: bytemuck::cast_slice(TRIANGLE_INDICES),
        usage: wgpu::BufferUsages::INDEX,
    });
    let initial_uniform = AsteroidUniform {
        model: glam::Mat4::IDENTITY.to_cols_array_2d(),
        view: glam::Mat4::IDENTITY.to_cols_array_2d(),
        projection: glam::Mat4::IDENTITY.to_cols_array_2d(),
    };
    let ubuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("asteroid_ubuf"),
        contents: bytemuck::bytes_of(&initial_uniform),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    });

    // Load a texture if the asset file is present, otherwise fall back
    // to a 2x2 white/checker default. The path matches the engine's
    // existing default-texture convention.
    let texture = if std::path::Path::new("assets/textures/DefaultTexture.png").exists() {
        Texture::from_file(device, queue, "assets/textures/DefaultTexture.png")?
    } else {
        Texture::create_default(device, queue)
    };

    let depth = DepthTexture::new(device, surface_size, "asteroid_depth");

    let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("asteroid_bgl"),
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

    let pipeline = PipelineBuilder::new(device, surface_format)
        .with_label("asteroid_pipeline")
        .with_shader(shader_src)?
        .with_vertex_layout::<AsteroidVertex>(ATTRIBUTES)
        .with_depth(wgpu::TextureFormat::Depth32Float)
        .with_bind_group_layout(bind_group_layout)
        .build()?;

    let bind_group = BindGroupBuilder::new(device, &pipeline.get_bind_group_layout(0))
        .with_label("asteroid_bg")
        .with_uniform(&ubuf, 0)
        .with_texture_sampler(texture.view(), texture.sampler(), 1)
        .build();

    Ok(AsteroidAssets {
        vertex_buffer: vbuf,
        index_buffer: ibuf,
        uniform_buffer: ubuf,
        bind_group,
        pipeline,
        depth_texture: depth,
        texture,
    })
}
