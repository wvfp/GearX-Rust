//! lifetime_system: tick down `LifetimeComponent::remaining` by dt.
//! When `remaining <= 0`, despawn the entity.

use bevy_ecs::prelude::*;

use crate::engine::ecs::{FrameTime, LifetimeComponent};

pub fn lifetime_system(
    time: Res<FrameTime>,
    mut commands: Commands,
    mut query: Query<(Entity, &mut LifetimeComponent)>,
) {
    let dt = time.0;
    for (entity, mut lt) in query.iter_mut() {
        lt.remaining -= dt;
        if lt.remaining <= 0.0 {
            commands.entity(entity).despawn();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lifetime_counts_down() {
        let mut world = World::new();
        world.insert_resource(FrameTime(1.0));
        let entity = world
            .spawn(LifetimeComponent {
                remaining: 3.0,
                total: 5.0,
            })
            .id();
        let mut schedule = Schedule::default();
        schedule.add_systems(lifetime_system);
        schedule.run(&mut world);

        let lt = world.get::<LifetimeComponent>(entity).unwrap();
        assert_eq!(lt.remaining, 2.0);
    }

    #[test]
    fn expired_entity_is_despawned() {
        let mut world = World::new();
        world.insert_resource(FrameTime(10.0));
        let entity = world
            .spawn(LifetimeComponent {
                remaining: 2.0,
                total: 5.0,
            })
            .id();
        let mut schedule = Schedule::default();
        schedule.add_systems(lifetime_system);
        schedule.run(&mut world);

        // After expiry, the entity should be despawned.
        assert!(world.get_entity(entity).is_err());
    }

    #[test]
    fn zero_remaining_despawns_immediately() {
        let mut world = World::new();
        world.insert_resource(FrameTime(0.0));
        let entity = world
            .spawn(LifetimeComponent {
                remaining: 0.0,
                total: 5.0,
            })
            .id();
        let mut schedule = Schedule::default();
        schedule.add_systems(lifetime_system);
        schedule.run(&mut world);

        // remaining - 0.0 = 0.0, which is <= 0.0, despawned.
        assert!(world.get_entity(entity).is_err());
    }
}
