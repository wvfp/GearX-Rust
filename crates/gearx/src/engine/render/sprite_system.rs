//! Collect `SpriteComponent` entities and submit instanced draws.
//!
//! Two-phase pipeline to avoid `&mut World` vs `&mut RenderPass`
//! borrow conflicts:
//!
//! 1. [`collect_sprites`] walks the world under a `&mut World` borrow
//!    and snapshots plain data.
//! 2. [`render_sprites`] buckets by atlas and emits one instanced
//!    draw per bucket.
//!
//! Both solid and textured sprites go through the same pipeline;
//! solids sample the pipeline's 1×1 white texture.

use bevy_ecs::world::World;
use glam::{Vec2, Vec3};

use crate::engine::camera::{Camera, OrthographicCamera};
use crate::engine::ecs::components::SpriteComponent;
use crate::engine::ecs::{CameraComponent, CameraType, TransformComponent};
use crate::engine::render::atlas::{AtlasRegion, AtlasRegistry};
use crate::engine::render::batcher::build_batches;
use crate::engine::render::sprite_pipeline::SpritePipeline;

/// Plain-data snapshot of a sprite, used to decouple world access
/// from render-pass access.
#[derive(Clone, Copy, Debug)]
pub struct SpriteInstance {
    pub position: Vec2,
    pub size: Vec2,
    pub color: [f32; 4],
    pub z_order: f32,
    /// `None` for solid sprites (white fallback texture).
    pub region: Option<AtlasRegion>,
    pub flip_x: bool,
    pub flip_y: bool,
}

impl SpriteInstance {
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

    /// Build a textured instance directly (tilemaps / text / UI).
    pub fn textured(
        position: Vec2,
        size: Vec2,
        color: [f32; 4],
        z_order: f32,
        region: AtlasRegion,
    ) -> Self {
        Self {
            position,
            size,
            color,
            z_order,
            region: Some(region),
            flip_x: false,
            flip_y: false,
        }
    }

    /// Build a solid instance that samples the white fallback texture
    /// (tilemap backgrounds, UI panels, ...).
    pub fn solid(position: Vec2, size: Vec2, color: [f32; 4], z_order: f32) -> Self {
        Self {
            position,
            size,
            color,
            z_order,
            region: None,
            flip_x: false,
            flip_y: false,
        }
    }
}

/// Walk every `SpriteComponent` in `world` and snapshot them into a
/// plain `Vec`, sorted by `z_order` ascending (back to front).
pub fn collect_sprites(world: &mut World) -> Vec<SpriteInstance> {
    let mut q = world.query::<&SpriteComponent>();
    let mut out: Vec<SpriteInstance> = q.iter(world).map(SpriteInstance::from_component).collect();
    out.sort_by(|a, b| {
        a.z_order
            .partial_cmp(&b.z_order)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    out
}

/// Pick the first orthographic camera in the world, falling back to a
/// default 10-unit-high ortho camera at the origin.
///
/// The editor view/play split lands in R3 (E1.4); R2 only unifies the
/// engine path onto `CameraComponent`.
pub fn active_camera(world: &mut World, aspect: f32) -> OrthographicCamera {
    let mut q = world.query::<(&CameraComponent, &TransformComponent)>();
    for (cam, transform) in q.iter(world) {
        match &cam.camera_type {
            CameraType::Orthographic(p) => {
                return OrthographicCamera {
                    position: transform.translation,
                    target: transform.translation - Vec3::Z,
                    up: Vec3::Y,
                    left: p.left,
                    right: p.right,
                    bottom: p.bottom,
                    top: p.top,
                    near: p.near,
                    far: p.far,
                };
            }
            CameraType::Perspective(_) => continue,
        }
    }
    OrthographicCamera::new(Vec3::new(0.0, 0.0, 10.0), Vec3::ZERO, 10.0, aspect)
}

/// Bucket the sprites and issue one instanced draw per atlas.
pub fn render_sprites<C: Camera>(
    sprites: &[SpriteInstance],
    camera: &C,
    queue: &wgpu::Queue,
    pass: &mut wgpu::RenderPass,
    pipeline: &SpritePipeline,
    _atlas: &AtlasRegistry,
) {
    pipeline.update_camera(queue, camera.view_matrix(), camera.projection_matrix());
    let batches = build_batches(sprites);
    pipeline.draw_batches(queue, pass, &batches);
}
