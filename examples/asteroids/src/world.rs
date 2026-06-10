//! Pure CPU world construction for the Asteroids demo.

use bevy_ecs::prelude::*;
use glam::{Quat, Vec3};
use rand::{rngs::StdRng, RngExt, SeedableRng};

use gearx::engine::ecs::{
    AabbComponent, AccelerationComponent, FrameTime, LifetimeComponent, MeshComponent,
    NameComponent, TransformComponent, VelocityComponent,
};

/// Number of asteroids spawned at world init. Picked to be small enough
/// to render at 60 FPS in v0.1 but large enough to demonstrate motion.
pub const NUM_ASTEROIDS: usize = 24;

/// Name given to the player entity. v0.1 has one player + N asteroids.
pub const PLAYER_NAME: &str = "player";

/// How big the play area is (the asteroid field extends `+- HALF` on each axis).
/// Asteroids that leave this box wrap around to the other side.
pub const HALF_EXTENT: f32 = 6.0;

/// Initial world-time / RNG seed for deterministic first frame.
pub const DEFAULT_SEED: u64 = 0xA57E_01D5;

/// Reserved for v0.2 — will let callers customize the asteroid field
/// without re-deriving the RNG. Stub for now.
#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct AsteroidSpec {
    pub position: Vec3,
    pub velocity: Vec3,
    pub lifetime: f32,
}

/// Pure CPU: build a fully populated world for the Asteroids demo.
///
/// `seed` is forwarded to the RNG so tests are deterministic. The returned
/// world contains:
/// - 1 player entity with `Transform` + `Mesh` + `Name("player")`.
/// - `NUM_ASTEROIDS` asteroid entities, each with `Transform` + `Velocity` +
///   `Rotation` (a Quat stored on the transform) + `Lifetime` + `Aabb` + `Name`.
pub fn spawn_initial_world(seed: u64) -> (World, [Entity; 1 + NUM_ASTEROIDS]) {
    let mut world = World::new();
    world.insert_resource(FrameTime(0.0));

    let mut entities: Vec<Entity> = Vec::with_capacity(1 + NUM_ASTEROIDS);
    entities.push(spawn_player(&mut world));

    let mut rng = StdRng::seed_from_u64(seed);
    for i in 0..NUM_ASTEROIDS {
        entities.push(spawn_asteroid(&mut world, i, &mut rng));
    }

    let arr: [Entity; 1 + NUM_ASTEROIDS] = entities
        .try_into()
        .expect("entity vec length matches array size");
    (world, arr)
}

fn spawn_player(world: &mut World) -> Entity {
    world
        .spawn((
            super::systems::PlayerTag,
            NameComponent(PLAYER_NAME.into()),
            TransformComponent {
                translation: Vec3::new(0.0, 0.0, 0.0),
                rotation: Quat::IDENTITY,
                scale: Vec3::splat(0.6),
            },
            // The player does NOT get a VelocityComponent by default — it
            // stays still unless the input system pushes it.
            MeshComponent::default(),
        ))
        .id()
}

fn spawn_asteroid(world: &mut World, idx: usize, rng: &mut StdRng) -> Entity {
    let pos = Vec3::new(
        rng.random_range(-HALF_EXTENT..HALF_EXTENT),
        rng.random_range(-HALF_EXTENT..HALF_EXTENT),
        0.0,
    );
    let vel = Vec3::new(
        rng.random_range(-1.0..1.0),
        rng.random_range(-1.0..1.0),
        0.0,
    );
    let lifetime = rng.random_range(3.0..6.0);
    let spin = Quat::from_rotation_z(rng.random_range(0.0..std::f32::consts::TAU));
    let scale = Vec3::splat(0.3);

    world
        .spawn((
            NameComponent(format!("asteroid-{idx}")),
            TransformComponent {
                translation: pos,
                rotation: spin,
                scale,
            },
            VelocityComponent(vel),
            AccelerationComponent(Vec3::new(0.0, 0.0, 0.0)),
            LifetimeComponent {
                remaining: lifetime,
                total: lifetime,
            },
            AabbComponent {
                min: pos - scale,
                max: pos + scale,
            },
            MeshComponent::default(),
        ))
        .id()
}

/// Build the per-frame schedule for the Asteroids demo.
///
/// System order is critical: acceleration feeds velocity, velocity
/// feeds position (transform), and position feeds the AABB. Wrap-around
/// runs after position. Lifetime despawns last so it sees the final
/// state.
///
/// `player_input_system` is NOT in this schedule because it requires
/// `Res<InputState>` (engine-owned). Callers can add it to their own
/// `Schedule` if they have the resource.
pub fn asteroid_schedule() -> Schedule {
    use gearx::engine::ecs::systems::{
        aabb_update_system, acceleration_system, lifetime_system, velocity_system,
    };
    use super::systems::{asteroid_spin_system, wrap_around_system};

    let mut schedule = Schedule::default();
    schedule.add_systems(
        (
            acceleration_system,
            velocity_system,
            aabb_update_system,
            wrap_around_system,
            asteroid_spin_system,
            lifetime_system,
        )
            .chain(),
    );
    schedule
}
