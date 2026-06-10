//! Render every `SpriteComponent` entity in a `bevy_ecs::World`
//! to an active `wgpu::RenderPass`.
//!
//! Two-phase pipeline to avoid `&mut World` vs `&mut wgpu::RenderPass`
//! borrow conflicts (bevy 0.19's `World::query` requires `&mut self`):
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
//!
//! v0.1 only renders the `Solid` variant on the GPU. The `Textured`
//! variant flows through `collect_sprites` so the CPU side can
//! already bucket by atlas (see
//! [`SpriteBuckets`](crate::engine::render::batcher::SpriteBuckets));
//! the actual GPU sampling lands in v0.2.

use bevy_ecs::world::World;
use glam::Vec2;

use crate::engine::camera::Camera;
use crate::engine::ecs::components::SpriteComponent;
use crate::engine::render::atlas::AtlasRegion;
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
    /// `None` for the legacy `Solid` path. `Some` for `Textured`
    /// sprites — the renderer can later group by `atlas_id` to
    /// minimise `set_bind_group` calls.
    pub region: Option<AtlasRegion>,
    pub flip_x: bool,
    pub flip_y: bool,
}

impl SpriteInstance {
    /// Build a snapshot from any `SpriteComponent` variant.
    pub fn from_component(s: &SpriteComponent) -> Self {
        match s {
            SpriteComponent::Solid {
                position,
                size,
                color,
                z_order,
            } => Self {
                position: *position,
                size: *size,
                color: *color,
                z_order: *z_order,
                region: None,
                flip_x: false,
                flip_y: false,
            },
            SpriteComponent::Textured {
                position,
                size,
                color,
                z_order,
                region,
                flip_x,
                flip_y,
            } => Self {
                position: *position,
                size: *size,
                color: *color,
                z_order: *z_order,
                region: Some(*region),
                flip_x: *flip_x,
                flip_y: *flip_y,
            },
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
///
/// v0.1: only `Solid` sprites reach the GPU. `Textured` sprites
/// are dropped at the draw boundary with a tracing warning — the
/// atlas path lights up in v0.2.
pub fn render_sprites<C: Camera>(
    sprites: &[SpriteInstance],
    camera: &C,
    queue: &wgpu::Queue,
    pass: &mut wgpu::RenderPass,
    pipeline: &SpritePipeline,
) {
    pipeline.update_camera(queue, camera.view_matrix(), camera.projection_matrix());

    for sprite in sprites {
        if sprite.region.is_some() {
            // v0.1 doesn't sample textures yet; skip the textured
            // sprite so the caller doesn't see a wrong-coloured
            // quad. v0.2 replaces this with the atlas-bucket path.
            tracing::debug!(target: "gearx::render", "skipping textured sprite (v0.1 draws solids only)");
            continue;
        }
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
