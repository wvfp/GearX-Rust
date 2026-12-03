//! aabb_update_system: rebuild Aabb from `transform.translation`.
//!
//! v0.1 simplification: the Aabb is treated as a half-extent box
//! centered on the entity's translation. The extent is read from
//! `transform.scale` — that is, `min = translation - scale`,
//! `max = translation + scale`. When the entity's
//! `transform.translation` changes, the Aabb moves with it.

use bevy_ecs::prelude::Query;

use crate::engine::ecs::{AabbComponent, TransformComponent};

pub fn aabb_update_system(mut query: Query<(&TransformComponent, &mut AabbComponent)>) {
    for (transform, mut aabb) in query.iter_mut() {
        let min = transform.translation - transform.scale;
        let max = transform.translation + transform.scale;
        aabb.min = min;
        aabb.max = max;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_ecs::prelude::*;
    use glam::Vec3;

    fn spawn_box(world: &mut World, pos: Vec3, scale: Vec3) -> Entity {
        world
            .spawn((
                TransformComponent {
                    translation: pos,
                    rotation: Default::default(),
                    scale,
                },
                AabbComponent::default(),
            ))
            .id()
    }

    #[test]
    fn aabb_initialized_at_translation_minus_scale() {
        let mut world = World::new();
        let entity = spawn_box(&mut world, Vec3::new(1.0, 2.0, 3.0), Vec3::splat(0.5));
        let mut schedule = Schedule::default();
        schedule.add_systems(aabb_update_system);
        schedule.run(&mut world);

        let aabb = world.get::<AabbComponent>(entity).unwrap();
        assert_eq!(aabb.min, Vec3::new(0.5, 1.5, 2.5));
        assert_eq!(aabb.max, Vec3::new(1.5, 2.5, 3.5));
    }

    #[test]
    fn aabb_tracks_moving_transform() {
        let mut world = World::new();
        let entity = spawn_box(&mut world, Vec3::ZERO, Vec3::splat(1.0));
        let mut schedule = Schedule::default();
        schedule.add_systems(aabb_update_system);

        // First run: aabb at origin
        schedule.run(&mut world);
        {
            let aabb = world.get::<AabbComponent>(entity).unwrap();
            assert_eq!(aabb.min, Vec3::splat(-1.0));
            assert_eq!(aabb.max, Vec3::splat(1.0));
        }

        // Move the transform and re-run
        world
            .get_mut::<TransformComponent>(entity)
            .unwrap()
            .translation = Vec3::new(10.0, 0.0, 0.0);
        schedule.run(&mut world);
        let aabb = world.get::<AabbComponent>(entity).unwrap();
        assert_eq!(aabb.min, Vec3::new(9.0, -1.0, -1.0));
        assert_eq!(aabb.max, Vec3::new(11.0, 1.0, 1.0));
    }
}
