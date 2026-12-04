//! E1.10 — read-only scene query tools.

use serde_json::{json, Value};

use super::{short_type_name, EditorContext, EditorTool, ToolError};
use crate::engine::editor::chrome::hierarchy::{entity_label, Hierarchy};
use crate::engine::editor::chrome::inspector::InspectorState;
use crate::engine::scene::count_user_entities;

/// High-level scene state.
pub struct GetSceneSummary;

impl EditorTool for GetSceneSummary {
    fn name(&self) -> &'static str {
        "get_scene_summary"
    }

    fn description(&self) -> &'static str {
        "Return entity count, editor mode and current selection."
    }

    fn invoke(&self, ctx: &mut EditorContext<'_>, _args: Value) -> Result<Value, ToolError> {
        let mode = match ctx.mode {
            crate::engine::editor::mode::EditorMode::Editor => "editor",
            crate::engine::editor::mode::EditorMode::Playing => "playing",
            crate::engine::editor::mode::EditorMode::Paused => "paused",
        };
        Ok(json!({
            "entities": count_user_entities(ctx.world),
            "mode": mode,
            "selected": ctx.selection.selected().map(|e| e.to_bits()),
        }))
    }
}

/// Every scene entity, sorted by name.
pub struct ListEntities;

impl EditorTool for ListEntities {
    fn name(&self) -> &'static str {
        "list_entities"
    }

    fn description(&self) -> &'static str {
        "List scene entities with ids, names and component counts."
    }

    fn invoke(&self, ctx: &mut EditorContext<'_>, _args: Value) -> Result<Value, ToolError> {
        let tree = Hierarchy::extract(ctx.world);
        let entities: Vec<Value> = tree
            .roots()
            .iter()
            .map(|entity| {
                json!({
                    "id": entity.to_bits(),
                    "name": entity_label(ctx.world, *entity),
                    "components": InspectorState::component_types(ctx.world, *entity).len(),
                })
            })
            .collect();
        Ok(json!(entities))
    }
}

/// One entity's component summary.
pub struct GetEntity;

impl EditorTool for GetEntity {
    fn name(&self) -> &'static str {
        "get_entity"
    }

    fn description(&self) -> &'static str {
        "Describe one entity by id, name or selection."
    }

    fn invoke(&self, ctx: &mut EditorContext<'_>, args: Value) -> Result<Value, ToolError> {
        let entity = ctx.resolve_entity(&args)?;
        if ctx.world.get_entity(entity).is_err() {
            return Err(ToolError::new(format!(
                "entity {} does not exist",
                entity.to_bits()
            )));
        }
        let types: Vec<String> = InspectorState::component_types(ctx.world, entity)
            .into_iter()
            .map(|name| short_type_name(&name).to_owned())
            .collect();
        Ok(json!({
            "id": entity.to_bits(),
            "name": entity_label(ctx.world, entity),
            "components": types,
        }))
    }
}

/// Entities carrying a given component.
pub struct FindEntitiesByComponent;

impl EditorTool for FindEntitiesByComponent {
    fn name(&self) -> &'static str {
        "find_entities_by_component"
    }

    fn description(&self) -> &'static str {
        "Find entities that have a component, e.g. SpriteComponent."
    }

    fn invoke(&self, ctx: &mut EditorContext<'_>, args: Value) -> Result<Value, ToolError> {
        let wanted = args
            .get("component")
            .and_then(Value::as_str)
            .ok_or_else(|| ToolError::new("missing `component`"))?;
        let wanted = short_type_name(wanted);

        let tree = Hierarchy::extract(ctx.world);
        let entities: Vec<Value> = tree
            .roots()
            .iter()
            .filter(|entity| {
                InspectorState::component_types(ctx.world, **entity)
                    .iter()
                    .any(|name| short_type_name(name).eq_ignore_ascii_case(wanted))
            })
            .map(|entity| {
                json!({
                    "id": entity.to_bits(),
                    "name": entity_label(ctx.world, *entity),
                })
            })
            .collect();
        Ok(json!(entities))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::ecs::components::NameComponent;
    use crate::engine::ecs::components::SpriteComponent;
    use crate::engine::editor::commands::CommandStack;
    use crate::engine::editor::mode::EditorMode;
    use crate::engine::editor::selection::SelectionResource;
    use bevy_ecs::prelude::World;
    use glam::Vec2;

    fn setup() -> (World, CommandStack, SelectionResource) {
        let mut world = World::new();
        world.spawn((
            NameComponent("hero".into()),
            SpriteComponent::solid(Vec2::ZERO, Vec2::ONE, [1.0, 0.0, 0.0]),
        ));
        world.spawn(NameComponent("rock".into()));
        (world, CommandStack::new(), SelectionResource::new())
    }

    fn run(
        tool: &dyn EditorTool,
        world: &mut World,
        commands: &mut CommandStack,
        selection: &mut SelectionResource,
        args: Value,
    ) -> Value {
        let mut requests = Vec::new();
        let mut ctx = EditorContext {
            world,
            commands,
            selection,
            mode: EditorMode::Editor,
            requests: &mut requests,
        };
        tool.invoke(&mut ctx, args).unwrap()
    }

    #[test]
    fn summary_reports_entity_count() {
        let (mut world, mut commands, mut selection) = setup();
        let value = run(
            &GetSceneSummary,
            &mut world,
            &mut commands,
            &mut selection,
            Value::Null,
        );
        assert_eq!(value["entities"], 2);
        assert_eq!(value["mode"], "editor");
    }

    #[test]
    fn list_entities_returns_sorted_names() {
        let (mut world, mut commands, mut selection) = setup();
        let value = run(
            &ListEntities,
            &mut world,
            &mut commands,
            &mut selection,
            Value::Null,
        );
        let names: Vec<&str> = value
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, vec!["hero", "rock"]);
    }

    #[test]
    fn get_entity_by_name() {
        let (mut world, mut commands, mut selection) = setup();
        let value = run(
            &GetEntity,
            &mut world,
            &mut commands,
            &mut selection,
            json!({"name": "hero"}),
        );
        let components = value["components"].as_array().unwrap();
        assert!(components.iter().any(|c| c == "SpriteComponent"));
    }

    #[test]
    fn find_by_component_filters() {
        let (mut world, mut commands, mut selection) = setup();
        let value = run(
            &FindEntitiesByComponent,
            &mut world,
            &mut commands,
            &mut selection,
            json!({"component": "SpriteComponent"}),
        );
        let entities = value.as_array().unwrap();
        assert_eq!(entities.len(), 1);
        assert_eq!(entities[0]["name"], "hero");
    }
}
