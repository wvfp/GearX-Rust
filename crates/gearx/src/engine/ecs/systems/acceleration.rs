//! acceleration_system: for every entity with both Velocity and
//! Acceleration, integrate `velocity += acceleration * dt`.

use bevy_ecs::prelude::*;

use crate::engine::ecs::{AccelerationComponent, FrameTime, VelocityComponent};

pub fn acceleration_system(
    time: Res<FrameTime>,
    mut query: Query<(&mut VelocityComponent, &AccelerationComponent)>,
) {
    let dt = time.0;
    for (mut vel, acc) in query.iter_mut() {
        vel.0 += acc.0 * dt;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    #[test]
    fn acceleration_changes_velocity() {
        let mut world = World::new();
        world.insert_resource(FrameTime(2.0));
        let entity = world
            .spawn((
                VelocityComponent(Vec3::new(1.0, 0.0, 0.0)),
                AccelerationComponent(Vec3::new(0.0, 1.0, 0.0)),
            ))
            .id();
        let mut schedule = Schedule::default();
        schedule.add_systems(acceleration_system);
        schedule.run(&mut world);

        let v = world.get::<VelocityComponent>(entity).unwrap();
        // initial 1.0 + (0,1,0) * 2 = (1, 2, 0)
        assert_eq!(v.0, Vec3::new(1.0, 2.0, 0.0));
    }

    #[test]
    fn zero_acceleration_keeps_velocity() {
        let mut world = World::new();
        world.insert_resource(FrameTime(5.0));
        let entity = world
            .spawn((
                VelocityComponent(Vec3::new(3.0, 0.0, 0.0)),
                AccelerationComponent(Vec3::ZERO),
            ))
            .id();
        let mut schedule = Schedule::default();
        schedule.add_systems(acceleration_system);
        schedule.run(&mut world);

        let v = world.get::<VelocityComponent>(entity).unwrap();
        assert_eq!(v.0, Vec3::new(3.0, 0.0, 0.0));
    }
}
