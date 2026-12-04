//! E1.11 — move tool: drag the selected sprite in the viewport.
//!
//! The drag mutates `SpriteComponent` live for immediate feedback; on
//! release [`finish`] produces an undoable `SetFieldCommand` covering
//! the whole gesture.

use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::World;
use glam::Vec2;
use serde_json::json;

use crate::engine::ecs::components::SpriteComponent;
use crate::engine::editor::commands::{Command, SetFieldCommand};

/// State captured when a move drag starts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MoveDrag {
    pub entity: Entity,
    /// Cursor position in world space when the drag started.
    pub start_world: Vec2,
    /// Sprite position when the drag started.
    pub start_position: Vec2,
}

/// Start dragging `entity` from `cursor`.
pub fn begin(world: &World, entity: Entity, cursor: Vec2) -> Option<MoveDrag> {
    let sprite = world.get::<SpriteComponent>(entity)?;
    Some(MoveDrag {
        entity,
        start_world: cursor,
        start_position: sprite.position(),
    })
}

/// Move the sprite by the cursor delta. Returns the new world position.
pub fn apply(world: &mut World, drag: &MoveDrag, cursor: Vec2) -> Option<Vec2> {
    let mut sprite = world.get_mut::<SpriteComponent>(drag.entity)?;
    let position = drag.start_position + (cursor - drag.start_world);
    match &mut *sprite {
        SpriteComponent::Solid { position: p, .. }
        | SpriteComponent::Textured { position: p, .. } => *p = position,
    }
    Some(position)
}

/// Undo command for a completed drag (`None` when nothing moved).
pub fn finish(world: &World, drag: &MoveDrag) -> Option<Box<dyn Command>> {
    let after = world.get::<SpriteComponent>(drag.entity)?.position();
    if after == drag.start_position {
        return None;
    }
    Some(Box::new(SetFieldCommand::with_before(
        drag.entity,
        "SpriteComponent",
        "position",
        json!([drag.start_position.x, drag.start_position.y]),
        json!([after.x, after.y]),
    )))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::editor::commands::CommandStack;

    fn spawn_sprite(world: &mut World, position: Vec2) -> Entity {
        world
            .spawn(SpriteComponent::solid(
                position,
                Vec2::splat(2.0),
                [1.0, 0.0, 0.0],
            ))
            .id()
    }

    #[test]
    fn drag_moves_sprite_position() {
        let mut world = World::new();
        let entity = spawn_sprite(&mut world, Vec2::new(1.0, 2.0));

        let drag = begin(&world, entity, Vec2::ZERO).unwrap();
        apply(&mut world, &drag, Vec2::new(3.0, -1.0)).unwrap();

        assert_eq!(
            world.get::<SpriteComponent>(entity).unwrap().position(),
            Vec2::new(4.0, 1.0)
        );
    }

    #[test]
    fn finish_command_undoes_whole_drag() {
        let mut world = World::new();
        let entity = spawn_sprite(&mut world, Vec2::new(1.0, 2.0));

        let drag = begin(&world, entity, Vec2::ZERO).unwrap();
        apply(&mut world, &drag, Vec2::new(3.0, -1.0)).unwrap();
        let command = finish(&world, &drag).expect("moved");

        let mut stack = CommandStack::new();
        stack.push(command, &mut world);
        stack.undo(&mut world);

        assert_eq!(
            world.get::<SpriteComponent>(entity).unwrap().position(),
            Vec2::new(1.0, 2.0)
        );
    }

    #[test]
    fn finish_returns_none_without_movement() {
        let mut world = World::new();
        let entity = spawn_sprite(&mut world, Vec2::ZERO);
        let drag = begin(&world, entity, Vec2::ZERO).unwrap();
        assert!(finish(&world, &drag).is_none());
    }
}
