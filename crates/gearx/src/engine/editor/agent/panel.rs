//! E1.10 / R5 — egui Agent panel backed by [`EngineHostCore`].

use std::sync::Arc;

use egui::Ui;

use super::backend::EditorAgentBackend;
use super::host::{EngineHostCore, WritePolicy};
use super::protocol::{AgentMessage, ToolCallRequest};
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
    core: EngineHostCore,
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
            core: EngineHostCore::with_defaults(WritePolicy::Confirm),
        }
    }

    pub fn with_backend(mut self, backend: Box<dyn EditorAgentBackend>) -> Self {
        self.core = EngineHostCore::new(self.core.registry(), backend, WritePolicy::Confirm);
        self
    }

    /// Shared registry, handed to the Play-mode agent when a play world starts.
    pub fn registry(&self) -> Arc<EditorToolRegistry> {
        self.core.registry()
    }

    pub fn pending(&self) -> Option<&ToolCallRequest> {
        self.core.pending()
    }

    /// Turn the current input into a reply + tool executions.
    pub fn submit(&mut self, ctx: &mut EditorContext<'_>) {
        let prompt = self.input.trim().to_owned();
        if prompt.is_empty() {
            return;
        }
        self.input.clear();
        let messages = self.core.submit(prompt, ctx);
        self.transcript.extend(messages);
    }

    /// Approve or cancel the parked write and continue the queue.
    pub fn confirm(&mut self, ctx: &mut EditorContext<'_>, approve: bool) {
        let messages = self.core.confirm(ctx, approve);
        self.transcript.extend(messages);
    }

    /// Append a message produced outside the tool loop (e.g. screenshot result).
    pub fn push_message(&mut self, message: AgentMessage) {
        self.transcript.push(message);
    }

    /// Draw the transcript, pending confirmation card and input field.
    pub fn render(&mut self, ui: &mut Ui, ctx: &mut EditorContext<'_>) {
        ui.horizontal(|ui| {
            ui.heading("Agent");
            ui.label(format!("{} tools", self.core.registry().names().len()));
        });
        ui.separator();

        // Reserve room for the input row, or for the confirmation card.
        let pending = self.core.pending().cloned();
        let reserve = if pending.is_some() { 104.0 } else { 64.0 };
        let list_height = (ui.available_height() - reserve).max(80.0);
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

            if let Some(call) = pending {
                ui.colored_label(
                    egui::Color32::YELLOW,
                    format!("Confirm write: {} {}", call.name, call.args),
                );
                ui.horizontal(|ui| {
                    if ui.button("Confirm").clicked() {
                        self.confirm(ctx, true);
                    }
                    if ui.button("Cancel").clicked() {
                        self.confirm(ctx, false);
                    }
                });
                return;
            }

            let submitted = ui
                .horizontal(|ui| {
                    let width = (ui.available_width() - 72.0).max(80.0);
                    let response = ui.add(
                        egui::TextEdit::singleline(&mut self.input)
                            .hint_text("自然语言或工具请求")
                            .desired_width(width),
                    );
                    let clicked = ui.button("Send").clicked();
                    clicked
                        || (response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                })
                .inner;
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
        requests: &'a mut Vec<super::super::tools::HostRequest>,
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
    fn panel_lists_entities() {
        let mut world = World::new();
        world.spawn(crate::engine::ecs::components::NameComponent("hero".into()));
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

        let mut panel = AgentPanel::new();
        panel.input = "列出所有 entity".into();
        panel.submit(&mut ctx);

        assert!(panel.transcript.iter().any(|message| matches!(
            message,
            AgentMessage::ToolResult { name, ok: true, .. } if name == "list_entities"
        )));
    }

    #[test]
    fn panel_spawn_requires_confirmation_and_is_undoable() {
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

        let mut panel = AgentPanel::new();
        panel.input = "加一个红色方块".into();
        panel.submit(&mut ctx);
        assert_eq!(count_user_entities(ctx.world), 0);
        assert!(panel.pending().is_some());

        panel.confirm(&mut ctx, true);
        assert_eq!(count_user_entities(ctx.world), 1);
        assert!(panel.pending().is_none());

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
