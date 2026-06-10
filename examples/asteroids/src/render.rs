//! Render the Asteroids world each frame.
//!
//! v0.1 draws N entities (1 player + `NUM_ASTEROIDS` asteroids) using
//! a single shared triangle mesh. The uniform buffer is rewritten for
//! every entity to update the model matrix. Instanced drawing is a v0.2
//! concern.
//!
//! The asteroids ECS world is owned by `main.rs` and passed in; we
//! deliberately keep it separate from `engine.world` because bevy_ecs
//! 0.15 has no first-class cross-world entity transfer.

use anyhow::Result;
use bevy_ecs::prelude::*;

use gearx::engine::camera::{Camera, PerspectiveCamera};
use gearx::engine::core::GearXEngine;
use gearx::engine::ecs::TransformComponent;
use gearx::engine::math;
use gearx::engine::render::DepthTexture;

use super::assets::{build_assets, AsteroidAssets, AsteroidUniform};

/// Background color for the asteroid viewport.
const CLEAR_COLOR: wgpu::Color = wgpu::Color {
    r: 0.05,
    g: 0.02,
    b: 0.1,
    a: 1.0,
};

/// Pairs the GPU assets with the camera used to view the asteroid field.
pub struct AsteroidRenderState {
    pub assets: AsteroidAssets,
    pub camera: PerspectiveCamera,
}

/// Render one frame: walk every `TransformComponent` in the asteroids
/// world and draw the shared triangle at that location. Asteroids and
/// the player share the mesh, so the only per-entity data is the model
/// matrix uploaded through the uniform buffer.
pub fn render_frame(
    engine: &mut GearXEngine,
    state: &mut AsteroidRenderState,
    world: &mut World,
    _dt: f32,
) -> Result<()> {
    // Collect transform matrices first so the immutable borrow on
    // `world` is released before we start touching the render backend
    // (which borrows `engine` for its own lifetime).
    let models: Vec<glam::Mat4> = {
        let mut q = world.query::<&TransformComponent>();
        q.iter(world).map(|t| t.matrix()).collect()
    };

    state.camera.set_aspect(engine.aspect_ratio());
    let view = state.camera.view_matrix();
    let projection = state.camera.projection_matrix();

    // Resize the depth texture if the surface was resized.
    let backend_size = engine.render_backend().size;
    if state.assets.depth_texture.texture.width() != backend_size.0
        || state.assets.depth_texture.texture.height() != backend_size.1
    {
        state.assets.depth_texture = DepthTexture::new(
            &engine.render_backend().device,
            backend_size,
            "asteroid_depth",
        );
    }

    let (surface_texture, mut encoder, view_tex) = engine.render_backend().begin_frame()?;

    {
        let mut render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("asteroid_pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view_tex,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(CLEAR_COLOR),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &state.assets.depth_texture.view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });

        render_pass.set_pipeline(&state.assets.pipeline);
        render_pass.set_bind_group(0, &state.assets.bind_group, &[]);
        render_pass.set_vertex_buffer(0, state.assets.vertex_buffer.slice(..));
        render_pass.set_index_buffer(
            state.assets.index_buffer.slice(..),
            wgpu::IndexFormat::Uint32,
        );

        // One draw call per entity. The uniform buffer is rewritten
        // before each draw, which is fine for v0.1's 25 entities.
        for model in models {
            let uniform = AsteroidUniform {
                model: model.to_cols_array_2d(),
                view: view.to_cols_array_2d(),
                projection: projection.to_cols_array_2d(),
            };
            engine.render_backend().queue.write_buffer(
                &state.assets.uniform_buffer,
                0,
                bytemuck::bytes_of(&uniform),
            );
            render_pass.draw_indexed(0..3, 0, 0..1);
        }
    }

    engine.render_backend().end_frame(surface_texture, encoder);
    Ok(())
}

/// Build the GPU assets, spawn the asteroids world, build the schedule,
/// and create a default top-down camera. The world + schedule are
/// returned separately so the caller can decide how to integrate them
/// with the engine.
pub fn setup_demo(engine: &mut GearXEngine) -> Result<(World, Schedule, AsteroidRenderState)> {
    use super::world::{asteroid_schedule, spawn_initial_world, DEFAULT_SEED};

    let (world, _entities) = spawn_initial_world(DEFAULT_SEED);
    let schedule = asteroid_schedule();

    let backend = engine.render_backend();
    let shader_src = std::fs::read_to_string("shaders/triangle.wgsl")?;
    let assets = build_assets(
        &backend.device,
        &backend.queue,
        backend.surface_config.format,
        backend.size,
        &shader_src,
    )?;

    let camera = PerspectiveCamera::new(
        math::Vec3::new(0.0, 0.0, 14.0),
        math::Vec3::ZERO,
        engine.aspect_ratio(),
    );

    Ok((world, schedule, AsteroidRenderState { assets, camera }))
}
