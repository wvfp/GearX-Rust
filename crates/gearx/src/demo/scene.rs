use gearx::engine::camera::{Camera, PerspectiveCamera};
use gearx::engine::core::GearXEngine;
use gearx::engine::math;
use gearx::engine::render::{BindGroupBuilder, DepthTexture, PipelineBuilder, Texture};
use wgpu::util::DeviceExt;

/// Path to a sample glb used by the demo. The fixture is checked in
/// at `assets/models/triangle.glb`. For v0.1 we skip the asset and
/// keep the hardcoded triangle if the file doesn't exist. Real glb
/// integration happens in M1.4 Asteroids demo.
pub const SAMPLE_GLB_PATH: &str = "assets/models/triangle.glb";

#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct Vertex {
    position: [f32; 3],
    color: [f32; 3],
    tex_coord: [f32; 2],
}

const VERTICES: &[Vertex] = &[
    Vertex { position: [-0.5, -0.5, 0.0], color: [1.0, 0.0, 0.0], tex_coord: [0.0, 0.0] },
    Vertex { position: [0.5, -0.5, 0.0], color: [0.0, 1.0, 0.0], tex_coord: [1.0, 0.0] },
    Vertex { position: [0.0, 0.5, 0.0], color: [0.0, 0.0, 1.0], tex_coord: [0.5, 1.0] },
];

const INDICES: &[u32] = &[0, 1, 2];

#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct UniformData {
    model: [[f32; 4]; 4],
    view: [[f32; 4]; 4],
    projection: [[f32; 4]; 4],
}

const VERTEX_ATTRIBUTES: &[wgpu::VertexAttribute] = &[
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

const CLEAR_COLOR: wgpu::Color = wgpu::Color {
    r: 0.1,
    g: 0.2,
    b: 0.3,
    a: 1.0,
};

pub struct SceneResources {
    pub vertex_buffer: wgpu::Buffer,
    pub index_buffer: wgpu::Buffer,
    pub uniform_buffer: wgpu::Buffer,
    pub bind_group: wgpu::BindGroup,
    pub pipeline: wgpu::RenderPipeline,
    pub depth_texture: DepthTexture,
    #[allow(dead_code)]
    pub texture: Texture,
    pub camera: PerspectiveCamera,
    pub rotation: f32,
}

pub fn setup_scene(backend: &gearx::engine::render::RenderBackend) -> anyhow::Result<SceneResources> {
    let device = &backend.device;
    let queue = &backend.queue;
    let format = backend.surface_config.format;

    let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("vertex_buffer"),
        contents: bytemuck::cast_slice(VERTICES),
        usage: wgpu::BufferUsages::VERTEX,
    });

    let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("index_buffer"),
        contents: bytemuck::cast_slice(INDICES),
        usage: wgpu::BufferUsages::INDEX,
    });

    let initial_uniform = UniformData {
        model: math::Mat4::IDENTITY.to_cols_array_2d(),
        view: math::Mat4::IDENTITY.to_cols_array_2d(),
        projection: math::Mat4::IDENTITY.to_cols_array_2d(),
    };

    let uniform_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("uniform_buffer"),
        contents: bytemuck::bytes_of(&initial_uniform),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    });

    let texture = if std::path::Path::new("assets/textures/DefaultTexture.png").exists() {
        Texture::from_file(device, queue, "assets/textures/DefaultTexture.png")?
    } else {
        Texture::create_default(device, queue)
    };

    let depth_texture = DepthTexture::new(device, backend.size, "depth_texture");

    let pipeline = PipelineBuilder::new(device, format)
        .with_label("triangle_pipeline")
        .with_shader(&std::fs::read_to_string("shaders/triangle.wgsl")?)?
        .with_vertex_layout::<Vertex>(VERTEX_ATTRIBUTES)
        .with_depth(wgpu::TextureFormat::Depth32Float)
        .with_bind_group_layout(device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("bind_group_layout"),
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
        }))
        .build()?;

    let bind_group = BindGroupBuilder::new(device, &pipeline.get_bind_group_layout(0))
        .with_label("bind_group")
        .with_uniform(&uniform_buffer, 0)
        .with_texture_sampler(texture.view(), texture.sampler(), 1)
        .build();

    let camera = PerspectiveCamera::new(
        math::Vec3::new(0.0, 0.0, 3.0),
        math::Vec3::ZERO,
        1280.0 / 720.0,
    );

    Ok(SceneResources {
        vertex_buffer,
        index_buffer,
        uniform_buffer,
        bind_group,
        pipeline,
        depth_texture,
        texture,
        camera,
        rotation: 0.0,
    })
}

pub fn render_frame(
    engine: &mut GearXEngine,
    scene: &mut SceneResources,
    dt: f32,
) -> anyhow::Result<()> {
    // M1.1: input-driven speed modulation
    //   W / S   → speed up / slow down triangle rotation
    //   mouse   → orbit the camera
    //   The input is read from the engine-level InputState (already bridged
    //   from winit by GearXEngine::run). The same state is mirrored into
    //   the ECS world resource, but the demo's frame callback can read
    //   the engine's copy directly.
    use gearx::engine::input::{Axis, Button};
    use winit::keyboard::KeyCode;
    let input = &engine.input_state;
    let base_speed = 0.5_f32;
    let speed_mod = if input.pressed(Button::Key(KeyCode::KeyW)) {
        4.0
    } else if input.pressed(Button::Key(KeyCode::KeyS)) {
        -2.0
    } else {
        1.0
    };
    scene.rotation += dt * base_speed * speed_mod;
    if scene.rotation > std::f32::consts::TAU {
        scene.rotation -= std::f32::consts::TAU;
    }

    // Mouse delta: orbit the camera around the origin. Delta is in
    // pixel units; a small factor keeps it usable.
    let mx = input.axis(Axis::MouseDeltaX);
    let my = input.axis(Axis::MouseDeltaY);
    if mx.abs() > 0.0 || my.abs() > 0.0 {
        let yaw = mx * 0.005;
        let pitch = -my * 0.005;
        // Translate the camera position relative to look-at.
        let offset = scene.camera.position() - math::Vec3::ZERO;
        let rot_y = math::Quat::from_rotation_y(yaw);
        let rot_x = math::Quat::from_rotation_x(pitch);
        let new_offset = rot_y * rot_x * offset;
        scene.camera.position = math::Vec3::ZERO + new_offset;
    }

    scene.camera.set_aspect(engine.aspect_ratio());

    let model = math::rotate_z(scene.rotation);
    let view = scene.camera.view_matrix();
    let projection = scene.camera.projection_matrix();

    let uniform_data = UniformData {
        model: model.to_cols_array_2d(),
        view: view.to_cols_array_2d(),
        projection: projection.to_cols_array_2d(),
    };

    let backend = engine.render_backend();
    backend.queue.write_buffer(&scene.uniform_buffer, 0, bytemuck::bytes_of(&uniform_data));

    if scene.depth_texture.texture.width() != backend.size.0
        || scene.depth_texture.texture.height() != backend.size.1
    {
        scene.depth_texture = DepthTexture::new(&backend.device, backend.size, "depth_texture");
    }

    let (surface_texture, encoder, view) = backend.begin_frame()?;
    let depth_view = &scene.depth_texture.view;

    let mut encoder = encoder;
    {
        let mut render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("render_pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(CLEAR_COLOR),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth_view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
        });

        render_pass.set_pipeline(&scene.pipeline);
        render_pass.set_bind_group(0, &scene.bind_group, &[]);
        render_pass.set_vertex_buffer(0, scene.vertex_buffer.slice(..));
        render_pass.set_index_buffer(scene.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
        render_pass.draw_indexed(0..3, 0, 0..1);
    }

    backend.end_frame(surface_texture, encoder);

    Ok(())
}
