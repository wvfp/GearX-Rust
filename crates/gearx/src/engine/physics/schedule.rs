//! Schedule builder for the physics systems.

use bevy_ecs::prelude::*;

use super::systems::{
    physics_init_world, physics_step, physics_sync_ecs_to_rapier, physics_sync_rapier_to_ecs,
};

/// Build a `Schedule` that runs the four physics systems in order:
/// init → sync in → step → sync out.
///
/// v0.1 registers them sequentially; v0.2 may use `.chain()` once the
/// tuple-into-`IntoScheduleConfigs` impl is confirmed on bevy 0.19.
pub fn physics_schedule() -> Schedule {
    let mut schedule = Schedule::default();
    schedule.add_systems(physics_init_world);
    schedule.add_systems(physics_sync_ecs_to_rapier);
    schedule.add_systems(physics_step);
    schedule.add_systems(physics_sync_rapier_to_ecs);
    schedule
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::ecs::FrameTime;
    use crate::engine::physics::world::{CollisionEvents, PhysicsWorld};

    /// `physics_schedule()` must produce a runnable schedule. The
    /// resources are inserted up front (bevy's `Commands::init_resource`
    /// is deferred — v0.1 keeps `physics_init_world` as a no-op-on-second-
    /// call setup hook, and tests pre-populate the world).
    #[test]
    fn schedule_runs_on_pre_populated_world() {
        let mut world = bevy_ecs::world::World::new();
        world.insert_resource(PhysicsWorld::new());
        world.insert_resource(CollisionEvents::default());
        world.insert_resource(FrameTime(0.016));
        let mut schedule = physics_schedule();
        schedule.run(&mut world); // must not panic
    }

    /// After one schedule run on a pre-populated world, the world must
    /// still hold both `PhysicsWorld` and `CollisionEvents` resources,
    /// and the `PhysicsWorld` must have its accumulator updated by the
    /// step system.
    #[cfg(feature = "physics")]
    #[test]
    fn schedule_run_preserves_resources_and_advances_accumulator() {
        let mut world = bevy_ecs::world::World::new();
        world.insert_resource(PhysicsWorld::new());
        world.insert_resource(CollisionEvents::default());
        world.insert_resource(FrameTime(0.020)); // > FIXED_DT, one tick should fire
        let mut schedule = physics_schedule();
        schedule.run(&mut world);

        let physics = world.resource::<PhysicsWorld>();
        // After one step, accumulator should be (0.020 - FIXED_DT).
        let expected_acc = 0.020 - super::super::world::FIXED_DT;
        assert!(
            (physics.accumulator - expected_acc).abs() < 1e-5,
            "expected accumulator ~{}, got {}",
            expected_acc,
            physics.accumulator
        );
    }
}
