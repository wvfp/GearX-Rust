//! E1.10 — scene edit tools. Every mutation goes through `CommandStack`.

use bevy_ecs::entity::Entity;
use glam::Vec2;
use serde_json::{json, Value};

use super::{EditorContext, EditorTool, ToolError};
use crate::engine::editor::commands::{
    DespawnEntityCommand, SetEntityNameCommand, SetFieldCommand, SetParentCommand,
    SpawnEntityCommand,
};

fn vec2_arg(args: &Value, key: &str, default: Vec2) -> Vec2 {
    args.get(key)
        .and_then(Value::as_array)
        .and_then(|values| {
            (values.len() == 2).then(|| {
                Vec2::new(
                    values[0].as_f64().unwrap_or(0.0) as f32,
                    values[1].as_f64().unwrap_or(0.0) as f32,
                )
            })
        })
        .unwrap_or(default)
}

fn color_arg(args: &Value, default: [f32; 3]) -> [f32; 3] {
    args.get("color")
        .and_then(Value::as_array)
        .filter(|values| values.len() >= 3)
        .map(|values| {
            [
                values[0].as_f64().unwrap_or(0.0) as f32,
                values[1].as_f64().unwrap_or(0.0) as f32,
                values[2].as_f64().unwrap_or(0.0) as f32,
            ]
        })
        .unwrap_or(default)
}

/// Spawn a named solid sprite.
pub struct SpawnEntity;

impl EditorTool for SpawnEntity {
    fn name(&self) -> &'static str {
        "spawn_entity"
    }

    fn description(&self) -> &'static str {
        "Spawn a solid sprite: {name?, position?: [x, y], color?: [r, g, b]}."
    }

    fn is_write(&self) -> bool {
        true
    }

    fn invoke(&self, ctx: &mut EditorContext<'_>, args: Value) -> Result<Value, ToolError> {
        let name = args.get("name").and_then(Value::as_str).unwrap_or("Sprite");
        let position = vec2_arg(&args, "position", Vec2::ZERO);
        let color = color_arg(&args, [0.55, 0.65, 0.85]);
        let command = SpawnEntityCommand::new(name, position, color);
        ctx.commands.push(Box::new(command), ctx.world);
        Ok(json!({ "ok": true, "name": name }))
    }
}

/// Despawn an entity (undo restores a snapshot).
pub struct DespawnEntity;

impl EditorTool for DespawnEntity {
    fn name(&self) -> &'static str {
        "despawn_entity"
    }

    fn description(&self) -> &'static str {
        "Despawn an entity by id, name or `selected: true`."
    }

    fn is_write(&self) -> bool {
        true
    }

    fn invoke(&self, ctx: &mut EditorContext<'_>, args: Value) -> Result<Value, ToolError> {
        let entity = ctx.resolve_entity(&args)?;
        if ctx.world.get_entity(entity).is_err() {
            return Err(ToolError::new(format!(
                "entity {} does not exist",
                entity.to_bits()
            )));
        }
        ctx.commands.push(
            Box::new(DespawnEntityCommand::new(ctx.world, entity)),
            ctx.world,
        );
        if ctx.selection.selected() == Some(entity) {
            ctx.selection.select(None);
        }
        Ok(json!({ "ok": true, "despawned": entity.to_bits() }))
    }
}

/// Edit one inspector field.
pub struct SetField;

impl EditorTool for SetField {
    fn name(&self) -> &'static str {
        "set_field"
    }

    fn description(&self) -> &'static str {
        "Set a component field: {target, component, field, value}."
    }

    fn is_write(&self) -> bool {
        true
    }

    fn invoke(&self, ctx: &mut EditorContext<'_>, args: Value) -> Result<Value, ToolError> {
        let entity = ctx.resolve_entity(&args)?;
        let component = args
            .get("component")
            .and_then(Value::as_str)
            .ok_or_else(|| ToolError::new("missing `component`"))?;
        let field = args
            .get("field")
            .and_then(Value::as_str)
            .ok_or_else(|| ToolError::new("missing `field`"))?;
        let value = args
            .get("value")
            .cloned()
            .ok_or_else(|| ToolError::new("missing `value`"))?;

        let command = SetFieldCommand::new(ctx.world, entity, component, field, value)
            .map_err(ToolError::new)?;
        ctx.commands.push(Box::new(command), ctx.world);
        Ok(json!({ "ok": true, "entity": entity.to_bits() }))
    }
}

/// Rename an entity.
pub struct SetEntityName;

impl EditorTool for SetEntityName {
    fn name(&self) -> &'static str {
        "set_entity_name"
    }

    fn description(&self) -> &'static str {
        "Rename an entity: {target, name}."
    }

    fn is_write(&self) -> bool {
        true
    }

    fn invoke(&self, ctx: &mut EditorContext<'_>, args: Value) -> Result<Value, ToolError> {
        let entity = ctx.resolve_entity(&args)?;
        let name = args
            .get("name")
            .and_then(Value::as_str)
            .ok_or_else(|| ToolError::new("missing `name`"))?;
        let command = SetEntityNameCommand::new(ctx.world, entity, name);
        ctx.commands.push(Box::new(command), ctx.world);
        Ok(json!({ "ok": true, "entity": entity.to_bits(), "name": name }))
    }
}

/// Re-parent an entity.
pub struct SetParent;

impl EditorTool for SetParent {
    fn name(&self) -> &'static str {
        "set_parent"
    }

    fn description(&self) -> &'static str {
        "Set an entity's editor parent: {target, parent?: id | null}."
    }

    fn is_write(&self) -> bool {
        true
    }

    fn invoke(&self, ctx: &mut EditorContext<'_>, args: Value) -> Result<Value, ToolError> {
        let child = ctx.resolve_entity(&args)?;
        let parent = args
            .get("parent")
            .and_then(Value::as_u64)
            .map(Entity::from_bits);
        let command = SetParentCommand::new(ctx.world, child, parent);
        ctx.commands.push(Box::new(command), ctx.world);
        Ok(json!({ "ok": true, "entity": child.to_bits() }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::ecs::components::NameComponent;
    use crate::engine::ecs::TransformComponent;
    use crate::engine::editor::commands::CommandStack;
    use crate::engine::editor::mode::EditorMode;
    use crate::engine::editor::selection::SelectionResource;
    use crate::engine::scene::count_user_entities;
    use bevy_ecs::prelude::World;

    fn context<'a>(
        world: &'a mut World,
        commands: &'a mut CommandStack,
        selection: &'a mut SelectionResource,
        requests: &'a mut Vec<super::super::HostRequest>,
    ) -> EditorContext<'a> {
        EditorContext {
            world,
            commands,
            selection,
            mode: EditorMode::Editor,
            requests,
        }
    }

    #[test]
    fn spawn_then_undo() {
        let mut world = World::new();
        let mut commands = CommandStack::new();
        let mut selection = SelectionResource::new();
        let mut requests = Vec::new();
        let mut ctx = context(&mut world, &mut commands, &mut selection, &mut requests);

        SpawnEntity
            .invoke(
                &mut ctx,
                json!({"name": "enemy", "position": [1.0, 2.0], "color": [1, 0, 0]}),
            )
            .unwrap();
        assert_eq!(count_user_entities(ctx.world), 1);

        ctx.commands.undo(ctx.world);
        assert_eq!(count_user_entities(ctx.world), 0);
    }

    #[test]
    fn despawn_selected_then_undo() {
        let mut world = World::new();
        let entity = world.spawn(NameComponent("hero".into())).id();
        let mut commands = CommandStack::new();
        let mut selection = SelectionResource::new();
        selection.select(Some(entity));
        let mut requests = Vec::new();
        let mut ctx = context(&mut world, &mut commands, &mut selection, &mut requests);

        DespawnEntity
            .invoke(&mut ctx, json!({"selected": true}))
            .unwrap();
        assert!(ctx.world.get_entity(entity).is_err());
        assert!(ctx.selection.selected().is_none());

        ctx.commands.undo(ctx.world);
        assert_eq!(count_user_entities(ctx.world), 1);
    }

    #[test]
    fn set_field_then_undo() {
        let mut world = World::new();
        let entity = world.spawn(TransformComponent::default()).id();
        let mut commands = CommandStack::new();
        let mut selection = SelectionResource::new();
        let mut requests = Vec::new();
        let mut ctx = context(&mut world, &mut commands, &mut selection, &mut requests);

        SetField
            .invoke(
                &mut ctx,
                json!({
                    "entity": entity.to_bits(),
                    "component": "TransformComponent",
                    "field": "translation",
                    "value": [3.0, 4.0, 0.0],
                }),
            )
            .unwrap();
        assert_eq!(
            ctx.world
                .get::<TransformComponent>(entity)
                .unwrap()
                .translation,
            glam::Vec3::new(3.0, 4.0, 0.0)
        );

        ctx.commands.undo(ctx.world);
        assert_eq!(
            ctx.world
                .get::<TransformComponent>(entity)
                .unwrap()
                .translation,
            glam::Vec3::ZERO
        );
    }

    #[test]
    fn set_name_then_undo() {
        let mut world = World::new();
        let entity = world.spawn(NameComponent("before".into())).id();
        let mut commands = CommandStack::new();
        let mut selection = SelectionResource::new();
        let mut requests = Vec::new();
        let mut ctx = context(&mut world, &mut commands, &mut selection, &mut requests);

        SetEntityName
            .invoke(
                &mut ctx,
                json!({"entity": entity.to_bits(), "name": "after"}),
            )
            .unwrap();
        assert_eq!(ctx.world.get::<NameComponent>(entity).unwrap().0, "after");

        ctx.commands.undo(ctx.world);
        assert_eq!(ctx.world.get::<NameComponent>(entity).unwrap().0, "before");
    }

    #[test]
    fn set_parent_then_undo() {
        use crate::engine::editor::commands::ParentComponent;

        let mut world = World::new();
        let parent = world.spawn(NameComponent("p".into())).id();
        let child = world.spawn(NameComponent("c".into())).id();
        let mut commands = CommandStack::new();
        let mut selection = SelectionResource::new();
        let mut requests = Vec::new();
        let mut ctx = context(&mut world, &mut commands, &mut selection, &mut requests);

        SetParent
            .invoke(
                &mut ctx,
                json!({"entity": child.to_bits(), "parent": parent.to_bits()}),
            )
            .unwrap();
        assert_eq!(
            ctx.world.get::<ParentComponent>(child).unwrap().0,
            Some(parent)
        );

        ctx.commands.undo(ctx.world);
        assert_eq!(ctx.world.get::<ParentComponent>(child).unwrap().0, None);
    }
}
