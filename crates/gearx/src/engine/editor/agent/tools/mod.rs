//! E1.10 — editor tool layer.
//!
//! Tools are synchronous, stateless and borrow the real editor [`World`]
//! for the duration of `invoke`. All mutations go through
//! [`CommandStack`], so Ctrl+Z covers agent edits exactly like manual
//! edits.

mod play_tools;
mod scene_edit;
mod scene_io;
mod scene_query;

use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;

use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::World;
use serde_json::Value;

use crate::engine::ecs::components::NameComponent;
use crate::engine::editor::commands::CommandStack;
use crate::engine::editor::mode::EditorMode;
use crate::engine::editor::selection::SelectionResource;

/// Failure returned by a tool. The message is shown verbatim in the
/// agent transcript.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolError(pub String);

impl ToolError {
    pub fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl fmt::Display for ToolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ToolError {}

/// Control actions queued by tools that the runtime must execute after the
/// UI pass (mode transitions cannot happen while the UI is being laid out).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayCommand {
    Start,
    Pause,
    Stop,
    Status,
}

/// Side effect requested by a tool. `EditorHandler` drains these after the
/// egui frame and performs the GPU / mode work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostRequest {
    Screenshot { path: Option<PathBuf> },
    Play(PlayCommand),
}

/// Everything a tool may touch. Built once per frame by the panel.
pub struct EditorContext<'a> {
    pub world: &'a mut World,
    pub commands: &'a mut CommandStack,
    pub selection: &'a mut SelectionResource,
    pub mode: EditorMode,
    /// Deferred side effects (screenshot / play control).
    pub requests: &'a mut Vec<HostRequest>,
}

impl EditorContext<'_> {
    /// Resolve an entity from `{"entity": id}`, `{"name": "..."}` or
    /// `{"selected": true}`.
    pub fn resolve_entity(&self, args: &Value) -> Result<Entity, ToolError> {
        if let Some(bits) = args.get("entity").and_then(Value::as_u64) {
            return Ok(Entity::from_bits(bits));
        }
        if args.get("selected").and_then(Value::as_bool) == Some(true) {
            return self
                .selection
                .selected()
                .ok_or_else(|| ToolError::new("nothing is selected"));
        }
        if let Some(name) = args
            .get("name")
            .or_else(|| args.get("target"))
            .and_then(Value::as_str)
        {
            let matches: Vec<Entity> = self
                .world
                .iter_entities()
                .filter(|entity| {
                    entity
                        .get::<NameComponent>()
                        .is_some_and(|n| n.0.eq_ignore_ascii_case(name))
                })
                .map(|entity| entity.id())
                .collect();
            return match matches.as_slice() {
                [entity] => Ok(*entity),
                [] => Err(ToolError::new(format!("no entity named `{name}`"))),
                _ => Err(ToolError::new(format!("multiple entities named `{name}`"))),
            };
        }
        Err(ToolError::new(
            "expected `entity` (id), `name`, or `selected: true`",
        ))
    }
}

/// One editor capability exposed to the agent.
pub trait EditorTool: Send + Sync {
    fn name(&self) -> &'static str;
    fn description(&self) -> &'static str;
    fn schema(&self) -> Value {
        Value::Null
    }
    /// Whether this tool mutates the authoring World and should be
    /// confirmed before it runs. Read-only and control tools return `false`.
    fn is_write(&self) -> bool {
        false
    }
    fn invoke(&self, ctx: &mut EditorContext<'_>, args: Value) -> Result<Value, ToolError>;
}

/// Name → tool map.
#[derive(Default)]
pub struct EditorToolRegistry {
    tools: BTreeMap<&'static str, Box<dyn EditorTool>>,
}

impl EditorToolRegistry {
    /// Registry with the 12 E1.10 tools.
    pub fn with_defaults() -> Self {
        let mut registry = Self::default();
        registry.register(scene_query::GetSceneSummary);
        registry.register(scene_query::ListEntities);
        registry.register(scene_query::GetEntity);
        registry.register(scene_query::FindEntitiesByComponent);
        registry.register(scene_edit::SpawnEntity);
        registry.register(scene_edit::DespawnEntity);
        registry.register(scene_edit::SetField);
        registry.register(scene_edit::SetEntityName);
        registry.register(scene_edit::SetParent);
        registry.register(scene_io::SaveScene);
        registry.register(scene_io::LoadScene);
        registry.register(scene_io::ListAssets);
        registry.register(play_tools::TakeScreenshot);
        registry.register(play_tools::RunPlayMode);
        registry
    }

    pub fn register(&mut self, tool: impl EditorTool + 'static) {
        self.tools.insert(tool.name(), Box::new(tool));
    }

    pub fn get(&self, name: &str) -> Option<&dyn EditorTool> {
        self.tools.get(name).map(|tool| tool.as_ref())
    }

    pub fn names(&self) -> Vec<&'static str> {
        self.tools.keys().copied().collect()
    }

    /// Whether `name` mutates the authoring World. Unknown tools error.
    pub fn is_write(&self, name: &str) -> Result<bool, ToolError> {
        let tool = self
            .get(name)
            .ok_or_else(|| ToolError::new(format!("unknown tool `{name}`")))?;
        Ok(tool.is_write())
    }

    pub fn invoke(
        &self,
        ctx: &mut EditorContext<'_>,
        name: &str,
        args: Value,
    ) -> Result<Value, ToolError> {
        let tool = self
            .get(name)
            .ok_or_else(|| ToolError::new(format!("unknown tool `{name}`")))?;
        tool.invoke(ctx, args)
    }
}

/// Short type name (`a::b::SpriteComponent` → `SpriteComponent`).
pub(crate) fn short_type_name(name: &str) -> &str {
    name.rsplit("::").next().unwrap_or(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::editor::commands::CommandStack;

    fn test_context<'a>(
        world: &'a mut World,
        commands: &'a mut CommandStack,
        selection: &'a mut SelectionResource,
        requests: &'a mut Vec<HostRequest>,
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
    fn registry_exposes_fourteen_tools() {
        let registry = EditorToolRegistry::with_defaults();
        assert_eq!(registry.names().len(), 14);
        assert!(registry.get("list_entities").is_some());
        assert!(registry.get("set_field").is_some());
        assert!(registry.get("list_assets").is_some());
        assert!(registry.get("take_screenshot").is_some());
        assert!(registry.get("run_play_mode").is_some());
    }

    #[test]
    fn registry_classifies_read_and_write_tools() {
        let registry = EditorToolRegistry::with_defaults();
        assert!(!registry.is_write("list_entities").unwrap());
        assert!(!registry.is_write("get_scene_summary").unwrap());
        assert!(!registry.is_write("list_assets").unwrap());
        assert!(!registry.is_write("take_screenshot").unwrap());
        assert!(!registry.is_write("run_play_mode").unwrap());
        assert!(registry.is_write("spawn_entity").unwrap());
        assert!(registry.is_write("despawn_entity").unwrap());
        assert!(registry.is_write("set_field").unwrap());
        assert!(registry.is_write("save_scene").unwrap());
        assert!(registry.is_write("load_scene").unwrap());
        assert!(registry.is_write("unknown").is_err());
    }

    #[test]
    fn resolve_entity_by_id_name_and_selection() {
        let mut world = World::new();
        let entity = world.spawn(NameComponent("hero".into())).id();
        let mut commands = CommandStack::new();
        let mut selection = SelectionResource::new();
        let mut requests = Vec::new();
        let ctx = test_context(&mut world, &mut commands, &mut selection, &mut requests);

        let by_id = ctx
            .resolve_entity(&serde_json::json!({ "entity": entity.to_bits() }))
            .unwrap();
        assert_eq!(by_id, entity);

        let by_name = ctx
            .resolve_entity(&serde_json::json!({ "name": "hero" }))
            .unwrap();
        assert_eq!(by_name, entity);

        let err = ctx
            .resolve_entity(&serde_json::json!({ "selected": true }))
            .unwrap_err();
        assert!(err.0.contains("nothing is selected"));
        assert!(ctx
            .resolve_entity(&serde_json::json!({ "name": "missing" }))
            .is_err());
    }

    #[test]
    fn invoke_unknown_tool_errors() {
        let mut world = World::new();
        let mut commands = CommandStack::new();
        let mut selection = SelectionResource::new();
        let mut requests = Vec::new();
        let mut ctx = test_context(&mut world, &mut commands, &mut selection, &mut requests);
        let registry = EditorToolRegistry::with_defaults();
        assert!(registry.invoke(&mut ctx, "nope", Value::Null).is_err());
    }
}
