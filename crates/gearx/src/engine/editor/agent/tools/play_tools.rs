//! R5 — screenshot and play-mode control tools.
//!
//! Both tools only enqueue a [`HostRequest`]; the editor runtime performs
//! the GPU readback / mode transition after the egui frame, where it has
//! access to the device and the window-less runtime.

use std::path::PathBuf;

use serde_json::{json, Value};

use super::{EditorContext, EditorTool, HostRequest, PlayCommand, ToolError};
use crate::engine::editor::mode::EditorMode;

fn mode_name(mode: EditorMode) -> &'static str {
    match mode {
        EditorMode::Editor => "editor",
        EditorMode::Playing => "playing",
        EditorMode::Paused => "paused",
    }
}

/// Capture the viewport into a PNG. The actual readback happens after the
/// UI pass, so this only records the request.
pub struct TakeScreenshot;

impl EditorTool for TakeScreenshot {
    fn name(&self) -> &'static str {
        "take_screenshot"
    }

    fn description(&self) -> &'static str {
        "Capture the viewport to a PNG: {path?}. Defaults to screenshots/shot_NNNN.png."
    }

    fn invoke(&self, ctx: &mut EditorContext<'_>, args: Value) -> Result<Value, ToolError> {
        let path = args.get("path").and_then(Value::as_str).map(PathBuf::from);
        ctx.requests
            .push(HostRequest::Screenshot { path: path.clone() });
        Ok(json!({
            "queued": true,
            "path": path.map(|p| p.display().to_string()),
        }))
    }
}

/// Start / pause / stop Play mode, or report the current mode.
pub struct RunPlayMode;

impl EditorTool for RunPlayMode {
    fn name(&self) -> &'static str {
        "run_play_mode"
    }

    fn description(&self) -> &'static str {
        "Control Play mode: {action: start|pause|stop|status}."
    }

    fn invoke(&self, ctx: &mut EditorContext<'_>, args: Value) -> Result<Value, ToolError> {
        let action = args
            .get("action")
            .and_then(Value::as_str)
            .unwrap_or("status")
            .to_ascii_lowercase();
        let command = match action.as_str() {
            "start" | "play" => PlayCommand::Start,
            "pause" => PlayCommand::Pause,
            "stop" => PlayCommand::Stop,
            "status" => {
                return Ok(json!({
                    "mode": mode_name(ctx.mode),
                    "queued": false,
                }));
            }
            other => {
                return Err(ToolError::new(format!(
                    "unknown action `{other}`; expected start, pause, stop or status"
                )));
            }
        };

        ctx.requests.push(HostRequest::Play(command));
        Ok(json!({
            "mode": mode_name(ctx.mode),
            "action": action,
            "queued": true,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::editor::commands::CommandStack;
    use crate::engine::editor::selection::SelectionResource;
    use bevy_ecs::prelude::World;

    fn context<'a>(
        world: &'a mut World,
        commands: &'a mut CommandStack,
        selection: &'a mut SelectionResource,
        requests: &'a mut Vec<HostRequest>,
        mode: EditorMode,
    ) -> EditorContext<'a> {
        EditorContext {
            world,
            commands,
            selection,
            mode,
            requests,
        }
    }

    #[test]
    fn screenshot_queues_request() {
        let mut world = World::new();
        let mut commands = CommandStack::new();
        let mut selection = SelectionResource::new();
        let mut requests = Vec::new();
        let mut ctx = context(
            &mut world,
            &mut commands,
            &mut selection,
            &mut requests,
            EditorMode::Editor,
        );

        let result = TakeScreenshot
            .invoke(&mut ctx, json!({"path": "out/shot.png"}))
            .unwrap();
        assert_eq!(result["queued"], true);
        assert_eq!(
            requests,
            vec![HostRequest::Screenshot {
                path: Some(PathBuf::from("out/shot.png"))
            }]
        );
    }

    #[test]
    fn run_play_mode_status_does_not_queue() {
        let mut world = World::new();
        let mut commands = CommandStack::new();
        let mut selection = SelectionResource::new();
        let mut requests = Vec::new();
        let mut ctx = context(
            &mut world,
            &mut commands,
            &mut selection,
            &mut requests,
            EditorMode::Playing,
        );

        let result = RunPlayMode
            .invoke(&mut ctx, json!({"action": "status"}))
            .unwrap();
        assert_eq!(result["mode"], "playing");
        assert_eq!(result["queued"], false);
        assert!(requests.is_empty());
    }

    #[test]
    fn run_play_mode_start_queues_play() {
        let mut world = World::new();
        let mut commands = CommandStack::new();
        let mut selection = SelectionResource::new();
        let mut requests = Vec::new();
        let mut ctx = context(
            &mut world,
            &mut commands,
            &mut selection,
            &mut requests,
            EditorMode::Editor,
        );

        RunPlayMode
            .invoke(&mut ctx, json!({"action": "start"}))
            .unwrap();
        assert_eq!(requests, vec![HostRequest::Play(PlayCommand::Start)]);
    }

    #[test]
    fn run_play_mode_rejects_unknown_action() {
        let mut world = World::new();
        let mut commands = CommandStack::new();
        let mut selection = SelectionResource::new();
        let mut requests = Vec::new();
        let mut ctx = context(
            &mut world,
            &mut commands,
            &mut selection,
            &mut requests,
            EditorMode::Editor,
        );

        assert!(RunPlayMode
            .invoke(&mut ctx, json!({"action": "explode"}))
            .is_err());
    }
}
