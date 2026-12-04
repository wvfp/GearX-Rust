//! E1.11 — select tool: pick the topmost sprite under the cursor.

use std::cmp::Ordering;

use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::World;
use glam::Vec2;

use crate::engine::ecs::components::SpriteComponent;

/// Topmost sprite whose rectangle contains `point` (world space).
///
/// Ties on `z_order` fall back to entity iteration order.
pub fn pick_entity(world: &World, point: Vec2) -> Option<Entity> {
    world
        .iter_entities()
        .filter_map(|entity| {
            entity
                .get::<SpriteComponent>()
                .map(|sprite| (entity.id(), sprite))
        })
        .filter(|(_, sprite)| {
            let center = sprite.position();
            let half = sprite.size() * 0.5;
            point.x >= center.x - half.x
                && point.x <= center.x + half.x
                && point.y >= center.y - half.y
                && point.y <= center.y + half.y
        })
        .max_by(|a, b| {
            a.1.z_order()
                .partial_cmp(&b.1.z_order())
                .unwrap_or(Ordering::Equal)
        })
        .map(|(entity, _)| entity)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::ecs::components::NameComponent;

    fn sprite(world: &mut World, name: &str, position: Vec2, size: Vec2, z: f32) -> Entity {
        world
            .spawn((
                NameComponent(name.into()),
                SpriteComponent::solid(position, size, [1.0, 1.0, 1.0]).with_z(z),
            ))
            .id()
    }

    #[test]
    fn picks_sprite_under_cursor() {
        let mut world = World::new();
        let hero = sprite(
            &mut world,
            "hero",
            Vec2::new(1.0, 0.0),
            Vec2::splat(2.0),
            0.0,
        );

        assert_eq!(pick_entity(&world, Vec2::new(1.5, 0.5)), Some(hero));
        assert_eq!(pick_entity(&world, Vec2::new(5.0, 5.0)), None);
    }

    #[test]
    fn picks_topmost_overlapping_sprite() {
        let mut world = World::new();
        sprite(&mut world, "back", Vec2::ZERO, Vec2::splat(4.0), 0.0);
        let front = sprite(&mut world, "front", Vec2::ZERO, Vec2::splat(2.0), 5.0);

        assert_eq!(pick_entity(&world, Vec2::ZERO), Some(front));
    }
}
