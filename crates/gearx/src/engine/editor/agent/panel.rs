//! E1.10 — egui Agent panel.

use egui::Ui;
use serde_json::json;

use super::backend::{EditorAgentBackend, RuleBasedBackend};
use super::protocol::{AgentMessage, AgentRequest};
use super::tools::{EditorContext, EditorToolRegistry};
use crate::engine::editor::mode::EditorMode;

/// Whether the agent may run tools in `mode` (editor only; play state
/// is a throwaway world).
pub fn can_accept_input(mode: EditorMode) -> bool {
    mode.is_editor()
}

/// Left-dock agent chat panel.
pub struct AgentPanel {
    pub transcript: Vec<AgentMessage>,
    pub input: String,
    backend: Box<dyn EditorAgentBackend>,
    registry: EditorToolRegistry,
}

impl Default for AgentPanel {
    fn default() -> Self {
        Self::new()
    }
}

impl AgentPanel {
    pub fn new() -> Self {
        Self {
            transcript: Vec::new(),
            input: String::new(),
            backend: Box::new(RuleBasedBackend),
            registry: EditorToolRegistry::with_defaults(),
        }
    }

    pub fn with_backend(mut self, backend: Box<dyn EditorAgentBackend>) -> Self {
        self.backend = backend;
        self
    }

    pub fn registry(&self) -> &EditorToolRegistry {
        &self.registry
    }

    /// Turn the current input into a reply + tool executions.
    pub fn submit(&mut self, ctx: &mut EditorContext<'_>) {
        let prompt = self.input.trim().to_owned();
        if prompt.is_empty() {
            return;
        }
        self.input.clear();
        self.transcript.push(AgentMessage::User(prompt.clone()));

        let request = AgentRequest {
            prompt,
            tools: self.registry.names(),
        };
        let reply = self.backend.respond(&request);
        if !reply.text.is_empty() {
            self.transcript.push(AgentMessage::Assistant(reply.text));
        }

        for call in reply.calls {
            self.transcript.push(AgentMessage::ToolCall {
                name: call.name.clone(),
                args: call.args.clone(),
            });
            match self.registry.invoke(ctx, &call.name, call.args) {
                Ok(output) => self.transcript.push(AgentMessage::ToolResult {
                    name: call.name,
                    ok: true,
                    output,
                }),
                Err(error) => self.transcript.push(AgentMessage::ToolResult {
                    name: call.name,
                    ok: false,
                    output: json!(error.0),
                }),
            }
        }
    }

    /// Draw the transcript, input field and send button.
    pub fn render(&mut self, ui: &mut Ui, ctx: &mut EditorContext<'_>) {
        ui.horizontal(|ui| {
            ui.heading("Agent");
            ui.label(format!("{} tools", self.registry.names().len()));
        });
        ui.separator();

        let list_height = (ui.available_height() - 72.0).max(80.0);
        egui::ScrollArea::vertical()
            .max_height(list_height)
            .auto_shrink([false, false])
            .stick_to_bottom(true)
            .show(ui, |ui| {
                if self.transcript.is_empty() {
                    ui.label("Ask: 列出所有 entity / 加一个红色方块 / 删除选中");
                }
                for message in &self.transcript {
                    let color = match message {
                        AgentMessage::User(_) => egui::Color32::LIGHT_BLUE,
                        AgentMessage::Assistant(_) => egui::Color32::GRAY,
                        AgentMessage::ToolCall { .. } => egui::Color32::YELLOW,
                        AgentMessage::ToolResult { ok: true, .. } => egui::Color32::LIGHT_GREEN,
                        AgentMessage::ToolResult { ok: false, .. } => egui::Color32::LIGHT_RED,
                    };
                    ui.colored_label(color, message.summary());
                }
            });

        ui.separator();
        let enabled = can_accept_input(ctx.mode);
        ui.add_enabled_ui(enabled, |ui| {
            if !enabled {
                ui.label("Stop play mode to edit with the agent.");
            }
            let response = ui.add(
                egui::TextEdit::singleline(&mut self.input)
                    .hint_text("自然语言或工具请求")
                    .desired_width(f32::INFINITY),
            );
            let submitted = ui.button("Send").clicked()
                || (response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
            if enabled && submitted {
                self.submit(ctx);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::editor::commands::CommandStack;
    use crate::engine::editor::selection::SelectionResource;
    use crate::engine::scene::count_user_entities;
    use bevy_ecs::prelude::World;

    fn context<'a>(
        world: &'a mut World,
        commands: &'a mut CommandStack,
        selection: &'a mut SelectionResource,
        mode: EditorMode,
    ) -> EditorContext<'a> {
        EditorContext {
            world,
            commands,
            selection,
            mode,
        }
    }

    #[test]
    fn panel_lists_entities() {
        let mut world = World::new();
        world.spawn(crate::engine::ecs::components::NameComponent("hero".into()));
        let mut commands = CommandStack::new();
        let mut selection = SelectionResource::new();
        let mut ctx = context(
            &mut world,
            &mut commands,
            &mut selection,
            EditorMode::Editor,
        );

        let mut panel = AgentPanel::new();
        panel.input = "列出所有 entity".into();
        panel.submit(&mut ctx);

        assert!(panel.transcript.iter().any(|message| matches!(
            message,
            AgentMessage::ToolResult { name, ok: true, .. } if name == "list_entities"
        )));
    }

    #[test]
    fn panel_spawn_is_undoable() {
        let mut world = World::new();
        let mut commands = CommandStack::new();
        let mut selection = SelectionResource::new();
        let mut ctx = context(
            &mut world,
            &mut commands,
            &mut selection,
            EditorMode::Editor,
        );

        let mut panel = AgentPanel::new();
        panel.input = "加一个红色方块".into();
        panel.submit(&mut ctx);
        assert_eq!(count_user_entities(ctx.world), 1);

        ctx.commands.undo(ctx.world);
        assert_eq!(count_user_entities(ctx.world), 0);
    }

    #[test]
    fn play_mode_disables_input() {
        assert!(!can_accept_input(EditorMode::Playing));
        assert!(!can_accept_input(EditorMode::Paused));
        assert!(can_accept_input(EditorMode::Editor));
    }
}
