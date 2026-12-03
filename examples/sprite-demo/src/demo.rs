//! Build the sprite world + GPU state for the 2D demo, and provide
//! a `render_frame` method that turns the world's `SpriteComponent`
//! entities into a wgpu command-buffer submission.

use anyhow::Result;
use bevy_ecs::world::World;
use glam::Vec2;
use wgpu::Device;

use gearx::engine::camera::OrthographicCamera;
use gearx::engine::ecs::components::SpriteComponent;
use gearx::engine::math;
use gearx::engine::render::SpritePipeline;

/// GPU + camera state held by the demo binary. The `World` (with
/// the sprite entities) lives outside this struct so the caller
/// can iterate it freely between frames.
pub struct SpriteDemoState {
    pub pipeline: SpritePipeline,
    pub camera: OrthographicCamera,
    pub viewport_size: (u32, u32),
    pub clear_color: wgpu::Color,
    /// Time at which the bouncing sprite was spawned. Used by
    /// `tick_sprites` to compute a bounce phase.
    pub spawn_time: std::time::Instant,
}

impl SpriteDemoState {
    pub fn new(
        device: &Device,
        surface_format: wgpu::TextureFormat,
        viewport: (u32, u32),
    ) -> Result<Self> {
        let shader_src = include_str!("../../../shaders/sprite.wgsl");
        let pipeline = SpritePipeline::new(
            device,
            surface_format,
            shader_src,
            None, // v0.1: no depth buffer for 2D sprites
        )?;
        let aspect = viewport.0 as f32 / viewport.1.max(1) as f32;
        let camera = OrthographicCamera::new(
            math::Vec3::new(0.0, 0.0, 10.0),
            math::Vec3::ZERO,
            // Half-height of 5 world units; aspect expands width.
            5.0,
            aspect,
        );
        Ok(Self {
            pipeline,
            camera,
            viewport_size: viewport,
            clear_color: wgpu::Color {
                r: 0.05,
                g: 0.04,
                b: 0.10,
                a: 1.0,
            },
            spawn_time: std::time::Instant::now(),
        })
    }

    /// Encode one frame: clear the surface, collect sprites from
    /// `world`, and emit a draw call per sprite. The caller is
    /// responsible for submitting the returned encoder via
    /// `RenderBackend::end_frame`.
    ///
    /// `view` and `encoder` come from `RenderBackend::begin_frame`.
    pub fn render_frame(
        &self,
        world: &mut World,
        device: &wgpu::Device,
        view: &wgpu::TextureView,
        encoder: &mut wgpu::CommandEncoder,
        queue: &wgpu::Queue,
    ) {
        // Snapshot sprites while the world borrow is exclusive.
        let sprites = gearx::engine::render::collect_sprites(world);
        let atlas = world
            .get_resource::<gearx::engine::render::AtlasRegistry>()
            .expect("spawn_world installs an AtlasRegistry");
        self.pipeline.prepare_atlases(device, queue, atlas);

        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("sprite_demo_pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(self.clear_color),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });

        gearx::engine::render::render_sprites(
            &sprites,
            &self.camera,
            queue,
            &mut pass,
            &self.pipeline,
            atlas,
        );
        // pass drops here, recording its draw commands into `encoder`.
    }
}

/// Populate a fresh `World` with two sprites: a red square that
/// stays put, and a blue square that bounces up and down.
pub fn spawn_world() -> World {
    let mut world = World::new();
    world.insert_resource(gearx::engine::render::AtlasRegistry::default());
    world.spawn(
        SpriteComponent::solid(Vec2::new(-1.5, 0.0), Vec2::new(1.0, 1.0), [0.9, 0.2, 0.2])
            .with_z(0.0),
    );
    world.spawn(
        SpriteComponent::solid(Vec2::new(1.5, 0.0), Vec2::new(1.0, 1.0), [0.2, 0.4, 0.9])
            .with_z(0.5),
    );
    world
}

/// Drive the bouncing sprite's position from elapsed time. The
/// red sprite stays fixed. Call once per frame before
/// [`SpriteDemoState::render_frame`].
pub fn tick_sprites(world: &mut World, spawn_time: std::time::Instant) {
    let t = spawn_time.elapsed().as_secs_f32();
    // Bouncing: triangle wave, period 2s, amplitude 1.5 world units.
    let phase = (t * 1.0).fract();
    let triangle = if phase < 0.5 {
        phase * 2.0
    } else {
        2.0 - phase * 2.0
    };
    let y = (triangle - 0.5) * 3.0; // [-1.5, 1.5]

    // Find the blue sprite (z_order 0.5) and update its position.
    let mut q = world.query::<&mut SpriteComponent>();
    for mut sprite in q.iter_mut(world) {
        if (sprite.z_order() - 0.5).abs() < f32::EPSILON {
            let mut pos = sprite.position();
            pos.y = y;
            sprite.set_position(pos);
        }
    }
}

// ---------------------------------------------------------------------------
// Unit tests — pure ECS, no GPU.
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use gearx::engine::render::collect_sprites;

    #[test]
    fn spawn_world_creates_two_sprites() {
        let mut world = spawn_world();
        let mut q = world.query::<&SpriteComponent>();
        let count = q.iter(&world).count();
        assert_eq!(count, 2);
    }

    #[test]
    fn collect_sprites_returns_snapshots() {
        let world = spawn_world();
        let sprites = {
            // `collect_sprites` needs `&mut World`, so we wrap the
            // borrow in a block and let it drop before any later
            // immutable use.
            let mut w = world;
            collect_sprites(&mut w)
        };
        assert_eq!(sprites.len(), 2);
        // After collect, sprites are sorted by z_order ascending.
        assert!(sprites[0].z_order <= sprites[1].z_order);
        // Both should be solid 1x1 squares.
        for s in &sprites {
            assert_eq!(s.size, Vec2::ONE);
        }
    }

    #[test]
    fn tick_moves_only_the_bouncing_sprite() {
        let mut world = spawn_world();
        // Snapshot the red sprite's position (z_order 0.0).
        let red_y_before = {
            let mut q = world.query::<&SpriteComponent>();
            q.iter(&world)
                .find(|s| s.z_order() == 0.0)
                .map(|s| s.position().y)
                .expect("red sprite")
        };

        // Advance time to a phase where the bouncing sprite is
        // definitely not at y=0.
        std::thread::sleep(std::time::Duration::from_millis(100));
        tick_sprites(
            &mut world,
            std::time::Instant::now() - std::time::Duration::from_millis(750),
        );

        let red_y_after = {
            let mut q = world.query::<&SpriteComponent>();
            q.iter(&world)
                .find(|s| s.z_order() == 0.0)
                .map(|s| s.position().y)
                .expect("red sprite")
        };
        assert_eq!(red_y_before, red_y_after, "red sprite must not move");
    }

    #[test]
    fn collect_sprites_sorts_by_z_order_ascending() {
        let mut world = World::new();
        world.spawn(SpriteComponent::solid(Vec2::ZERO, Vec2::ONE, [1.0; 3]).with_z(5.0));
        world.spawn(SpriteComponent::solid(Vec2::ZERO, Vec2::ONE, [1.0; 3]).with_z(-1.0));
        world.spawn(SpriteComponent::solid(Vec2::ZERO, Vec2::ONE, [1.0; 3]).with_z(2.0));

        let sprites = collect_sprites(&mut world);
        let zs: Vec<f32> = sprites.iter().map(|s| s.z_order).collect();
        assert_eq!(zs, vec![-1.0, 2.0, 5.0]);
    }
}
