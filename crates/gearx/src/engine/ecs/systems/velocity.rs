//! velocity_system: for every entity with both Transform and Velocity,
//! integrate `transform.translation += velocity * dt`.

use bevy_ecs::prelude::*;

use crate::engine::ecs::{FrameTime, TransformComponent, VelocityComponent};

pub fn velocity_system(
    time: Res<FrameTime>,
    mut query: Query<(&mut TransformComponent, &VelocityComponent)>,
) {
    let dt = time.0;
    for (mut transform, vel) in query.iter_mut() {
        transform.translation += vel.0 * dt;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::ecs::{FrameTime, TransformComponent, VelocityComponent};
    use glam::Vec3;

    fn setup() -> (World, Schedule, Entity) {
        let mut world = World::new();
        world.insert_resource(FrameTime(0.0));
        let entity = world
            .spawn((
                TransformComponent::default(),
                VelocityComponent(Vec3::new(1.0, 0.0, 0.0)),
            ))
            .id();
        let mut schedule = Schedule::default();
        schedule.add_systems(velocity_system);
        (world, schedule, entity)
    }

    #[test]
    fn velocity_translates_transform_per_dt() {
        let (mut world, mut schedule, entity) = setup();
        world.insert_resource(FrameTime(2.0));
        schedule.run(&mut world);

        let t = world.get::<TransformComponent>(entity).unwrap();
        assert_eq!(t.translation, Vec3::new(2.0, 0.0, 0.0));
    }

    #[test]
    fn zero_velocity_keeps_transform_still() {
        let (mut world, mut schedule, entity) = setup();
        // Override the entity's velocity to zero
        world.get_mut::<VelocityComponent>(entity).unwrap().0 = Vec3::ZERO;
        world.insert_resource(FrameTime(5.0));
        schedule.run(&mut world);

        let t = world.get::<TransformComponent>(entity).unwrap();
        assert_eq!(t.translation, Vec3::ZERO);
    }

    #[test]
    fn velocity_with_no_transform_is_skipped() {
        // Velocity without Transform should be silently ignored (no panic).
        let mut world = World::new();
        world.insert_resource(FrameTime(1.0));
        world.spawn(VelocityComponent(Vec3::new(1.0, 0.0, 0.0)));
        let mut schedule = Schedule::default();
        schedule.add_systems(velocity_system);
        schedule.run(&mut world); // must not panic
    }
}
