//! E1.10 — scene / asset IO tools.

use std::path::PathBuf;

use serde_json::{json, Value};

use super::{EditorContext, EditorTool, ToolError};
use crate::engine::editor::chrome::asset_browser::{AssetBrowser, AssetPanelState};
use crate::engine::scene;

fn path_arg(args: &Value, key: &str) -> Result<PathBuf, ToolError> {
    args.get(key)
        .and_then(Value::as_str)
        .map(PathBuf::from)
        .ok_or_else(|| ToolError::new(format!("missing `{key}`")))
}

/// Save the editor scene as RON.
pub struct SaveScene;

impl EditorTool for SaveScene {
    fn name(&self) -> &'static str {
        "save_scene"
    }

    fn description(&self) -> &'static str {
        "Save the current scene: {path, name?}."
    }

    fn is_write(&self) -> bool {
        true
    }

    fn invoke(&self, ctx: &mut EditorContext<'_>, args: Value) -> Result<Value, ToolError> {
        let path = path_arg(&args, "path")?;
        let name = args.get("name").and_then(Value::as_str).unwrap_or("editor");
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| ToolError::new(format!("create {}: {e}", parent.display())))?;
            }
        }
        scene::save(ctx.world, name, &path)
            .map_err(|e| ToolError::new(format!("save {}: {e}", path.display())))?;
        Ok(json!({ "ok": true, "path": path.display().to_string(), "name": name }))
    }
}

/// Replace the editor scene from a RON file. Clears the undo history.
pub struct LoadScene;

impl EditorTool for LoadScene {
    fn name(&self) -> &'static str {
        "load_scene"
    }

    fn description(&self) -> &'static str {
        "Load a scene from RON: {path}. Clears undo history."
    }

    fn is_write(&self) -> bool {
        true
    }

    fn invoke(&self, ctx: &mut EditorContext<'_>, args: Value) -> Result<Value, ToolError> {
        let path = path_arg(&args, "path")?;
        let scene = scene::load(&path)
            .map_err(|e| ToolError::new(format!("load {}: {e}", path.display())))?;
        scene::apply_to_world(ctx.world, &scene);
        ctx.commands.clear();
        ctx.selection.select(None);
        Ok(json!({ "ok": true, "entities": scene.entities.len() }))
    }
}

/// List project assets.
pub struct ListAssets;

impl EditorTool for ListAssets {
    fn name(&self) -> &'static str {
        "list_assets"
    }

    fn description(&self) -> &'static str {
        "List files under the asset root: {root?, extension?}."
    }

    fn invoke(&self, ctx: &mut EditorContext<'_>, args: Value) -> Result<Value, ToolError> {
        let _ = ctx;
        let root = args
            .get("root")
            .and_then(Value::as_str)
            .map(PathBuf::from)
            .unwrap_or_else(AssetPanelState::default_root);
        let browser = AssetBrowser::scan(&root);
        let mut entries: Vec<String> = browser
            .entries()
            .iter()
            .map(|path| {
                path.strip_prefix(&root)
                    .unwrap_or(path)
                    .display()
                    .to_string()
            })
            .collect();
        if let Some(extension) = args.get("extension").and_then(Value::as_str) {
            entries.retain(|entry| {
                entry
                    .rsplit('.')
                    .next()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case(extension))
            });
        }
        entries.sort();
        Ok(json!({
            "root": root.display().to_string(),
            "entries": entries,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::ecs::components::{NameComponent, SpriteComponent};
    use crate::engine::editor::commands::CommandStack;
    use crate::engine::editor::mode::EditorMode;
    use crate::engine::editor::selection::SelectionResource;
    use crate::engine::scene::count_user_entities;
    use bevy_ecs::prelude::World;
    use glam::Vec2;

    fn context<'a>(
        world: &'a mut World,
        commands: &'a mut CommandStack,
        selection: &'a mut SelectionResource,
        requests: &'a mut Vec<crate::engine::editor::agent::tools::HostRequest>,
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
    fn save_and_load_scene_roundtrip() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("nested").join("scene.ron");

        let mut world = World::new();
        world.spawn((
            NameComponent("hero".into()),
            SpriteComponent::solid(Vec2::new(1.0, 2.0), Vec2::ONE, [1.0, 0.0, 0.0]),
        ));
        let mut commands = CommandStack::new();
        let mut selection = SelectionResource::new();

        {
            let mut requests = Vec::new();
            let mut ctx = context(&mut world, &mut commands, &mut selection, &mut requests);
            SaveScene
                .invoke(&mut ctx, json!({"path": path.display().to_string()}))
                .unwrap();
        }
        assert!(path.exists());

        let mut fresh = World::new();
        let mut commands2 = CommandStack::new();
        let mut selection2 = SelectionResource::new();
        {
            let mut requests = Vec::new();
            let mut ctx = context(&mut fresh, &mut commands2, &mut selection2, &mut requests);
            let result = LoadScene
                .invoke(&mut ctx, json!({"path": path.display().to_string()}))
                .unwrap();
            assert_eq!(result["entities"], 1);
        }
        assert_eq!(count_user_entities(&fresh), 1);
        assert!(fresh
            .iter_entities()
            .any(|entity| entity.get::<SpriteComponent>().is_some()));
    }

    #[test]
    fn load_scene_clears_history() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("scene.ron");
        let mut source = World::new();
        source.spawn(NameComponent("a".into()));
        scene::save(&source, "test", &path).unwrap();

        let mut world = World::new();
        let mut commands = CommandStack::new();
        let mut selection = SelectionResource::new();
        commands.push(
            Box::new(crate::engine::editor::commands::SpawnEntityCommand::new(
                "temp",
                Vec2::ZERO,
                [1.0, 1.0, 1.0],
            )),
            &mut world,
        );
        assert!(commands.can_undo());

        let mut requests = Vec::new();
        let mut ctx = context(&mut world, &mut commands, &mut selection, &mut requests);
        LoadScene
            .invoke(&mut ctx, json!({"path": path.display().to_string()}))
            .unwrap();
        assert!(!ctx.commands.can_undo());
    }

    #[test]
    fn list_assets_filters_extension() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("a.png"), b"").unwrap();
        std::fs::write(tmp.path().join("b.txt"), b"").unwrap();

        let mut world = World::new();
        let mut commands = CommandStack::new();
        let mut selection = SelectionResource::new();
        let mut requests = Vec::new();
        let mut ctx = context(&mut world, &mut commands, &mut selection, &mut requests);

        let result = ListAssets
            .invoke(
                &mut ctx,
                json!({"root": tmp.path().display().to_string(), "extension": "png"}),
            )
            .unwrap();
        let entries = result["entries"].as_array().unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0], "a.png");
    }
}
