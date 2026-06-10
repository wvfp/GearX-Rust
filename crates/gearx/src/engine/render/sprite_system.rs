//! Render every `SpriteComponent` entity in a `bevy_ecs::World`
//! to an active `wgpu::RenderPass`.
//!
//! Two-phase pipeline to avoid `&mut World` vs `&mut wgpu::RenderPass`
//! borrow conflicts (bevy 0.15's `World::query` requires `&mut self`):
//!
//! 1. [`collect_sprites`] walks the world under a `&mut World` borrow
//!    and returns a plain `Vec<SpriteInstance>`.
//! 2. [`render_sprites`] takes the slice and emits draw calls. The
//!    caller is free to hold any other `&mut` (encoder, queue, ...)
//!    alongside.
//!
//! ## Per-sprite cost
//!
//! One `wgpu::Queue::write_buffer` (sprite uniform) + one
//! `RenderPass::draw_indexed(0..6, 0, 0..1)` per visible sprite.
//! See [`SpritePipeline`](crate::engine::render::SpritePipeline)
//! for the shared quad mesh and alpha-blending state.

use bevy_ecs::world::World;
use glam::Vec2;

use crate::engine::camera::Camera;
use crate::engine::ecs::components::SpriteComponent;
use crate::engine::render::sprite_pipeline::SpritePipeline;

/// Plain-data snapshot of a sprite, used to decouple world access
/// from render-pass access. Copy semantics — `Vec2` and `[f32; 4]`
/// are both `Copy`.
#[derive(Clone, Copy, Debug)]
pub struct SpriteInstance {
    pub position: Vec2,
    pub size: Vec2,
    pub color: [f32; 4],
    pub z_order: f32,
}

impl SpriteInstance {
    fn from_component(s: &SpriteComponent) -> Self {
        Self {
            position: s.position,
            size: s.size,
            color: s.color,
            z_order: s.z_order,
        }
    }
}

/// Walk every `SpriteComponent` in `world` and snapshot them into a
/// plain `Vec`. Run this **before** beginning the render pass so
/// the `&mut World` borrow is dropped.
pub fn collect_sprites(world: &mut World) -> Vec<SpriteInstance> {
    let mut q = world.query::<&SpriteComponent>();
    let mut out: Vec<SpriteInstance> = q.iter(world).map(SpriteInstance::from_component).collect();
    // Sort by z_order ascending so smaller values draw first (i.e.
    // further back). v0.1 does this in-place; v0.2 will move the
    // sort into a sprite-batch builder.
    out.sort_by(|a, b| {
        a.z_order
            .partial_cmp(&b.z_order)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    out
}

/// Issue one draw call per sprite. The render pass must already
/// be active.
pub fn render_sprites<C: Camera>(
    sprites: &[SpriteInstance],
    camera: &C,
    queue: &wgpu::Queue,
    pass: &mut wgpu::RenderPass,
    pipeline: &SpritePipeline,
) {
    pipeline.update_camera(queue, camera.view_matrix(), camera.projection_matrix());

    for sprite in sprites {
        // z_order is mapped to the model matrix's z translation so
        // the depth test (Less) orders sprites correctly when a
        // depth buffer is bound. With no depth buffer, draw order
        // (z_order ascending, see `collect_sprites`) is the only
        // ordering signal.
        let model = glam::Mat4::from_scale_rotation_translation(
            glam::Vec3::new(sprite.size.x, sprite.size.y, 1.0),
            glam::Quat::IDENTITY,
            glam::Vec3::new(sprite.position.x, sprite.position.y, sprite.z_order),
        );
        pipeline.update_sprite(queue, model, sprite.color);
        pipeline.draw(pass);
    }
}
