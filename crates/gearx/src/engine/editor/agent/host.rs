//! R5 — in-process agent host.
//!
//! `EngineHostCore` is the synchronous, in-process counterpart to the
//! kernel's TCP `HostState`: it owns the backend, the tool registry and
//! the pending-write queue, and is driven once per frame with the live
//! editor world (through [`EditorContext`]).
//!
//! The same host instance is shared by the editor panel (which requires
//! an explicit confirmation for world writes) and by the Play-mode ECS
//! agent (which auto-approves a read/edit whitelist).

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

use super::backend::{EditorAgentBackend, RuleBasedBackend};
use super::protocol::{AgentMessage, AgentRequest, ToolCallRequest};
use super::tools::{EditorContext, EditorToolRegistry, ToolError};

/// How world-mutating tools are handled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WritePolicy {
    /// Queue the call and wait for `confirm`.
    #[default]
    Confirm,
    /// Execute immediately (used by the Play-mode agent in a throwaway world).
    AutoApprove,
}

/// Backend + tool registry + deferred-call queue.
pub struct EngineHostCore {
    /// `Mutex` keeps the host `Send + Sync` for use as an ECS resource,
    /// without tightening [`EditorAgentBackend`] to `Sync`.
    backend: Mutex<Box<dyn EditorAgentBackend>>,
    registry: Arc<EditorToolRegistry>,
    pending: Option<ToolCallRequest>,
    deferred: VecDeque<ToolCallRequest>,
    policy: WritePolicy,
    allowed: Option<Vec<&'static str>>,
}

impl EngineHostCore {
    /// Default host: rule-based backend + the 14 editor tools.
    pub fn with_defaults(policy: WritePolicy) -> Self {
        Self::new(
            Arc::new(EditorToolRegistry::with_defaults()),
            Box::new(RuleBasedBackend),
            policy,
        )
    }

    pub fn new(
        registry: Arc<EditorToolRegistry>,
        backend: Box<dyn EditorAgentBackend>,
        policy: WritePolicy,
    ) -> Self {
        Self {
            backend: Mutex::new(backend),
            registry,
            pending: None,
            deferred: VecDeque::new(),
            policy,
            allowed: None,
        }
    }

    /// Restrict the tools this host may run (unknown names error out).
    pub fn with_allowed_tools(mut self, names: Vec<&'static str>) -> Self {
        self.allowed = Some(names);
        self
    }

    pub fn registry(&self) -> Arc<EditorToolRegistry> {
        self.registry.clone()
    }

    pub fn pending(&self) -> Option<&ToolCallRequest> {
        self.pending.as_ref()
    }

    pub fn policy(&self) -> WritePolicy {
        self.policy
    }

    /// Send a prompt through the backend and run every returned call.
    ///
    /// Read tools execute inline. Under [`WritePolicy::Confirm`] the first
    /// write is parked in `pending` and the remaining calls wait; a new
    /// prompt is rejected until it is confirmed or cancelled.
    pub fn submit(&mut self, prompt: String, ctx: &mut EditorContext<'_>) -> Vec<AgentMessage> {
        let mut out = Vec::new();
        if let Some(pending) = &self.pending {
            out.push(AgentMessage::Assistant(format!(
                "Pending write `{}` — confirm or cancel it first.",
                pending.name
            )));
            return out;
        }
        let prompt = prompt.trim().to_owned();
        if prompt.is_empty() {
            return out;
        }
        out.push(AgentMessage::User(prompt.clone()));

        let request = AgentRequest {
            prompt,
            tools: self.registry.names(),
        };
        let reply = {
            let mut backend = self.backend.lock().expect("agent backend poisoned");
            backend.respond(&request)
        };
        if !reply.text.is_empty() {
            out.push(AgentMessage::Assistant(reply.text));
        }
        self.deferred.extend(reply.calls);
        self.advance(ctx, &mut out);
        out
    }

    /// Approve or discard the parked write, then continue the queue.
    pub fn confirm(&mut self, ctx: &mut EditorContext<'_>, approve: bool) -> Vec<AgentMessage> {
        let mut out = Vec::new();
        let Some(call) = self.pending.take() else {
            return out;
        };
        if approve {
            self.invoke(ctx, call, &mut out);
        } else {
            out.push(AgentMessage::ToolResult {
                name: call.name,
                ok: false,
                output: json!("cancelled"),
            });
        }
        self.advance(ctx, &mut out);
        out
    }

    /// Run one tool directly (Play-mode agent path), honouring the whitelist.
    pub fn invoke_direct(
        &self,
        ctx: &mut EditorContext<'_>,
        name: &str,
        args: Value,
    ) -> Result<Value, ToolError> {
        self.check_allowed(name)?;
        self.registry.invoke(ctx, name, args)
    }

    fn check_allowed(&self, name: &str) -> Result<(), ToolError> {
        if let Some(allowed) = &self.allowed {
            if !allowed.contains(&name) {
                return Err(ToolError::new(format!(
                    "tool `{name}` is not allowed in this mode"
                )));
            }
        }
        Ok(())
    }

    fn advance(&mut self, ctx: &mut EditorContext<'_>, out: &mut Vec<AgentMessage>) {
        while let Some(call) = self.deferred.pop_front() {
            let is_write = self.registry.is_write(&call.name).unwrap_or(false);
            if is_write && self.policy == WritePolicy::Confirm {
                self.pending = Some(call);
                return;
            }
            self.invoke(ctx, call, out);
        }
    }

    fn invoke(
        &mut self,
        ctx: &mut EditorContext<'_>,
        call: ToolCallRequest,
        out: &mut Vec<AgentMessage>,
    ) {
        out.push(AgentMessage::ToolCall {
            name: call.name.clone(),
            args: call.args.clone(),
        });
        let result = match self.check_allowed(&call.name) {
            Ok(()) => self.registry.invoke(ctx, &call.name, call.args),
            Err(error) => Err(error),
        };
        match result {
            Ok(output) => out.push(AgentMessage::ToolResult {
                name: call.name,
                ok: true,
                output,
            }),
            Err(error) => out.push(AgentMessage::ToolResult {
                name: call.name,
                ok: false,
                output: json!(error.0),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::editor::commands::CommandStack;
    use crate::engine::editor::mode::EditorMode;
    use crate::engine::editor::selection::SelectionResource;
    use crate::engine::scene::count_user_entities;
    use bevy_ecs::prelude::World;

    fn context<'a>(
        world: &'a mut World,
        commands: &'a mut CommandStack,
        selection: &'a mut SelectionResource,
        requests: &'a mut Vec<super::super::tools::HostRequest>,
    ) -> EditorContext<'a> {
        EditorContext {
            world,
            commands,
            selection,
            mode: EditorMode::Editor,
            requests,
        }
    }

    struct Fixture {
        world: World,
        commands: CommandStack,
        selection: SelectionResource,
        requests: Vec<super::super::tools::HostRequest>,
    }

    impl Fixture {
        fn new() -> Self {
            Self {
                world: World::new(),
                commands: CommandStack::new(),
                selection: SelectionResource::new(),
                requests: Vec::new(),
            }
        }

        fn ctx(&mut self) -> EditorContext<'_> {
            context(
                &mut self.world,
                &mut self.commands,
                &mut self.selection,
                &mut self.requests,
            )
        }
    }

    /// Backend that replays a fixed list of calls once.
    struct ScriptedBackend(Vec<ToolCallRequest>);

    impl EditorAgentBackend for ScriptedBackend {
        fn respond(&mut self, _request: &AgentRequest) -> super::super::protocol::AgentReply {
            super::super::protocol::AgentReply {
                text: String::new(),
                calls: std::mem::take(&mut self.0),
            }
        }
    }

    fn scripted(calls: Vec<ToolCallRequest>) -> EngineHostCore {
        EngineHostCore::new(
            Arc::new(EditorToolRegistry::with_defaults()),
            Box::new(ScriptedBackend(calls)),
            WritePolicy::Confirm,
        )
    }

    #[test]
    fn host_is_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<EngineHostCore>();
    }

    #[test]
    fn read_tool_executes_immediately() {
        let mut fixture = Fixture::new();
        let mut host = EngineHostCore::with_defaults(WritePolicy::Confirm);
        let mut ctx = fixture.ctx();
        let messages = host.submit("列出所有 entity".into(), &mut ctx);
        assert!(messages.iter().any(|message| matches!(
            message,
            AgentMessage::ToolResult { name, ok: true, .. } if name == "list_entities"
        )));
        assert!(host.pending().is_none());
    }

    #[test]
    fn write_tool_is_parked_until_confirmed() {
        let mut fixture = Fixture::new();
        let mut host = EngineHostCore::with_defaults(WritePolicy::Confirm);
        {
            let mut ctx = fixture.ctx();
            host.submit("加一个红色方块".into(), &mut ctx);
        }
        assert_eq!(
            host.pending().map(|call| call.name.as_str()),
            Some("spawn_entity")
        );
        assert_eq!(count_user_entities(&fixture.world), 0);

        {
            let mut ctx = fixture.ctx();
            let messages = host.submit("再加一个".into(), &mut ctx);
            assert!(matches!(messages.as_slice(), [AgentMessage::Assistant(_)]));
        }
        assert!(host.pending().is_some());

        {
            let mut ctx = fixture.ctx();
            host.confirm(&mut ctx, true);
        }
        assert_eq!(count_user_entities(&fixture.world), 1);
        assert!(host.pending().is_none());
    }

    #[test]
    fn cancelled_write_does_not_touch_world() {
        let mut fixture = Fixture::new();
        let mut host = EngineHostCore::with_defaults(WritePolicy::Confirm);
        {
            let mut ctx = fixture.ctx();
            host.submit("加一个红色方块".into(), &mut ctx);
            let messages = host.confirm(&mut ctx, false);
            assert!(messages
                .iter()
                .any(|message| matches!(message, AgentMessage::ToolResult { ok: false, .. })));
        }
        assert_eq!(count_user_entities(&fixture.world), 0);
        assert!(host.pending().is_none());
    }

    #[test]
    fn multiple_writes_are_confirmed_one_by_one() {
        let mut fixture = Fixture::new();
        let mut host = scripted(vec![
            ToolCallRequest::new("spawn_entity", json!({"name": "a"})),
            ToolCallRequest::new("spawn_entity", json!({"name": "b"})),
        ]);

        {
            let mut ctx = fixture.ctx();
            host.submit("two".into(), &mut ctx);
        }
        assert_eq!(count_user_entities(&fixture.world), 0);
        assert!(host.pending().is_some());

        {
            let mut ctx = fixture.ctx();
            host.confirm(&mut ctx, true);
        }
        assert_eq!(count_user_entities(&fixture.world), 1);
        assert!(host.pending().is_some());

        {
            let mut ctx = fixture.ctx();
            host.confirm(&mut ctx, true);
        }
        assert_eq!(count_user_entities(&fixture.world), 2);
        assert!(host.pending().is_none());
    }

    #[test]
    fn auto_approve_runs_writes_inline() {
        let mut fixture = Fixture::new();
        let mut host = EngineHostCore::with_defaults(WritePolicy::AutoApprove);
        {
            let mut ctx = fixture.ctx();
            host.submit("加一个红色方块".into(), &mut ctx);
        }
        assert_eq!(count_user_entities(&fixture.world), 1);
        assert!(host.pending().is_none());
    }

    #[test]
    fn whitelist_blocks_other_tools() {
        let mut fixture = Fixture::new();
        let mut host = EngineHostCore::with_defaults(WritePolicy::AutoApprove)
            .with_allowed_tools(vec!["list_entities"]);
        {
            let mut ctx = fixture.ctx();
            let messages = host.submit("加一个红色方块".into(), &mut ctx);
            assert!(messages
                .iter()
                .any(|message| matches!(message, AgentMessage::ToolResult { ok: false, .. })));
        }
        assert_eq!(count_user_entities(&fixture.world), 0);
    }
}
