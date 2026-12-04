//! R5 — Play-mode ECS agent.
//!
//! When a play world starts, the editor installs one [`PlayAgent`] entity
//! plus a [`PlayAgentHost`] resource. An exclusive `Update` system wakes
//! the agent on its interval, asks the shared [`EngineHostCore`] for a
//! reply and runs the resulting tools against the play world. The play
//! world is a throwaway clone, so writes are auto-approved and limited
//! to a whitelist that excludes disk IO and host control.

use std::sync::Arc;

use bevy_ecs::prelude::*;

use crate::engine::ecs::FrameTime;
use crate::engine::editor::agent::backend::RuleBasedBackend;
use crate::engine::editor::agent::host::{EngineHostCore, WritePolicy};
use crate::engine::editor::agent::protocol::AgentMessage;
use crate::engine::editor::agent::tools::{EditorContext, EditorToolRegistry};
use crate::engine::editor::commands::CommandStack;
use crate::engine::editor::mode::EditorMode;
use crate::engine::editor::selection::SelectionResource;
use crate::engine::runtime::{EngineRuntime, FramePhase};

/// Tools the Play agent may run. Disk IO (`save_scene` / `load_scene`) and
/// host control (screenshot / play mode) are excluded.
pub const PLAY_ALLOWED_TOOLS: &[&str] = &[
    "get_scene_summary",
    "list_entities",
    "get_entity",
    "find_entities_by_component",
    "spawn_entity",
    "despawn_entity",
    "set_field",
    "set_entity_name",
    "set_parent",
    "list_assets",
];

/// One autonomous agent living in the play world.
///
/// `remaining == 0` means "unlimited"; otherwise the agent acts that many
/// times and then stays idle.
#[derive(Component, Debug, Clone)]
pub struct PlayAgent {
    pub prompt: String,
    pub interval: f32,
    pub timer: f32,
    pub remaining: u32,
}

/// Shared host for all play agents. The command stack and selection live
/// here (not as ECS resources) because the tool layer needs both for every
/// call.
#[derive(Resource)]
pub struct PlayAgentHost {
    pub core: EngineHostCore,
    pub commands: CommandStack,
    pub selection: SelectionResource,
}

impl PlayAgentHost {
    pub fn new(core: EngineHostCore) -> Self {
        Self {
            core,
            commands: CommandStack::new(),
            selection: SelectionResource::new(),
        }
    }
}

/// Install the play-agent resources, default entity and Update system.
/// Idempotent: repeated `start_play` calls are ignored.
pub fn install(runtime: &mut EngineRuntime, registry: Arc<EditorToolRegistry>) {
    {
        let world = runtime.world_mut();
        if world.get_resource::<PlayAgentHost>().is_some() {
            return;
        }

        let core = EngineHostCore::new(
            registry,
            Box::new(RuleBasedBackend),
            WritePolicy::AutoApprove,
        )
        .with_allowed_tools(PLAY_ALLOWED_TOOLS.to_vec());

        world.insert_resource(PlayAgentHost::new(core));
        world.spawn(PlayAgent {
            prompt: "加一个红色方块".into(),
            interval: 3.0,
            timer: 0.0,
            remaining: 1,
        });
    }

    runtime.add_systems(FramePhase::Update, play_agent_system);
}

/// Wake due play agents and run their tool calls against the play world.
pub fn play_agent_system(world: &mut World) {
    let dt = world
        .get_resource::<FrameTime>()
        .map(|time| time.0)
        .unwrap_or(0.0);

    let mut prompt = None;
    {
        let mut query = world.query::<&mut PlayAgent>();
        for mut agent in query.iter_mut(world) {
            agent.timer += dt;
            if agent.timer < agent.interval {
                continue;
            }
            agent.timer = 0.0;
            if agent.remaining != 0 {
                agent.remaining -= 1;
            }
            prompt = Some(agent.prompt.clone());
            break;
        }
    }
    let Some(prompt) = prompt else {
        return;
    };

    let Some(mut host) = world.remove_resource::<PlayAgentHost>() else {
        return;
    };
    let mut requests = Vec::new();

    {
        let mut ctx = EditorContext {
            world,
            commands: &mut host.commands,
            selection: &mut host.selection,
            mode: EditorMode::Playing,
            requests: &mut requests,
        };
        let messages = host.core.submit(prompt, &mut ctx);
        for message in messages {
            if let AgentMessage::ToolResult { name, ok, output } = message {
                tracing::info!(
                    target: "gearx::editor::play_agent",
                    tool = %name,
                    ok,
                    %output,
                    "play agent tool result"
                );
            }
        }
    }

    world.insert_resource(host);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::scene::count_user_entities;

    fn world_with_agent(prompt: &str, interval: f32, remaining: u32) -> World {
        let mut world = World::new();
        world.insert_resource(FrameTime(0.0));

        let core = EngineHostCore::new(
            Arc::new(EditorToolRegistry::with_defaults()),
            Box::new(RuleBasedBackend),
            WritePolicy::AutoApprove,
        )
        .with_allowed_tools(PLAY_ALLOWED_TOOLS.to_vec());
        world.insert_resource(PlayAgentHost::new(core));
        world.spawn(PlayAgent {
            prompt: prompt.into(),
            interval,
            timer: 0.0,
            remaining,
        });
        world
    }

    #[test]
    fn play_agent_executes_write_action() {
        let mut world = world_with_agent("加一个红色方块", 1.0, 1);
        world.insert_resource(FrameTime(1.0));
        play_agent_system(&mut world);
        assert_eq!(count_user_entities(&world), 1);
    }

    #[test]
    fn play_agent_reads_do_not_change_scene() {
        let mut world = world_with_agent("列出所有 entity", 1.0, 1);
        world.insert_resource(FrameTime(1.0));
        play_agent_system(&mut world);
        assert_eq!(count_user_entities(&world), 0);
    }

    #[test]
    fn play_agent_waits_for_interval() {
        let mut world = world_with_agent("加一个红色方块", 5.0, 0);
        world.insert_resource(FrameTime(1.0));
        play_agent_system(&mut world);
        assert_eq!(count_user_entities(&world), 0);

        world.insert_resource(FrameTime(4.0));
        play_agent_system(&mut world);
        assert_eq!(count_user_entities(&world), 1);
    }

    #[test]
    fn install_is_idempotent() {
        let mut runtime = EngineRuntime::new();
        let registry = Arc::new(EditorToolRegistry::with_defaults());
        install(&mut runtime, registry.clone());
        install(&mut runtime, registry);

        assert!(runtime.world().get_resource::<PlayAgentHost>().is_some());
        let agents = runtime
            .world()
            .iter_entities()
            .filter(|entity| entity.get::<PlayAgent>().is_some())
            .count();
        assert_eq!(agents, 1);
    }
}
