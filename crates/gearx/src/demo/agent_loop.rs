//! Plan 1 / Task 1.10: One-Agent decision loop.
//!
//! Spawns one `AgentBundle` into a fresh bevy World, runs `n_cycles` ticks.
//! On every cycle where the Agent's trigger says "fire", it asks
//! `MockBackend` for a response, and — if the response contains a
//! `ToolCall` — invokes the tool from the engine's `ToolRegistry`.
//!
//! Returns the number of times the tool was actually invoked so the
//! caller can assert that the round-trip worked.

use std::sync::Arc;

use bevy_ecs::prelude::*;
use bevy_ecs::schedule::Schedule;
use pollster::block_on;

use gearx::engine::kernel::agent_core::backend::{LlmResponse, MockBackend, ToolCall};
use gearx::engine::kernel::agent_core::tool::ToolContext;
use gearx::engine::kernel::agent_core::{LlmBackend, Tool, LlmRequest, Message};
use gearx::engine::modules::agent_runtime::{
    AgentBundle, AgentId, AgentState, DecisionTrigger, EventKind, Persona,
};

use super::echo_tool::{EchoArgs, EchoTool};

#[derive(Debug, Clone, Copy)]
pub struct AgentLoopReport {
    pub cycles: u32,
    pub tool_invocations: u32,
    /// Number of times the Agent accumulated an assistant + tool result pair
    /// (i.e. a "turn" in the multi-turn tool loop).
    pub turns: u32,
}

/// Build the bevy World, spawn the Agent, and run the loop for `n_cycles`.
pub fn run(n_cycles: u32) -> AgentLoopReport {
    let mut world = World::new();
    let mut schedule = Schedule::default();

    let mock: Arc<MockBackend> = Arc::new(MockBackend::new(vec![
        LlmResponse {
            content: "I'll echo back.".into(),
            tool_calls: vec![ToolCall {
                name: "echo".into(),
                args: serde_json::json!({ "message": "hello from agent" }),
                id: Some("call_demo_1".into()),
            }],
        },
        LlmResponse {
            content: "(no tool call this time)".into(),
            tool_calls: vec![],
        },
        LlmResponse {
            content: "Echo again.".into(),
            tool_calls: vec![ToolCall {
                name: "echo".into(),
                args: serde_json::json!({ "message": "second invocation" }),
                id: Some("call_demo_2".into()),
            }],
        },
    ]));

    let bundle = AgentBundle::new(
        AgentId::new("demo.guide"),
        Persona::new("Guide")
            .with_backstory("A test NPC for Plan 1 / Task 1.10.")
            .with_system_prompt("You always call the `echo` tool when asked to greet."),
    )
    .with_trigger(DecisionTrigger::default()
        .with_interval(std::time::Duration::from_millis(50))
        .with_event_cooldown(std::time::Duration::from_millis(20))
        .on(EventKind::PlayerSpoken));

    world.spawn(bundle.into_components());

    let mut invocations: u32 = 0;
    let mut turns: u32 = 0;
    let backend = mock.clone();

    // Growing multi-turn history: starts with a system prompt, then accumulates
    // (assistant tool_call + tool result) pairs as the loop runs.
    let mut messages: Vec<Message> = vec![Message {
        role: "system".into(),
        content: "You always call the `echo` tool when asked to greet.".into(),
        tool_call_id: None,
        name: None,
    }];

    for cycle in 0..n_cycles {
        // Make sure the agent is allowed to fire (skip if already thinking).
        let mut should_decide = false;
        {
            let mut q = world.query::<(&AgentState, &mut DecisionTrigger)>();
            for (state, mut trigger) in q.iter_mut(&mut world) {
                if state.is_disabled() {
                    continue;
                }
                let now = std::time::Instant::now();
                if trigger.should_fire(now) {
                    should_decide = true;
                    trigger.mark_decided(now);
                }
            }
        }

        if should_decide {
            // Per-turn user prompt (the only "user" message in the demo).
            messages.push(Message {
                role: "user".into(),
                content: format!("cycle {cycle}"),
                tool_call_id: None,
                name: None,
            });

            let req = LlmRequest {
                model: "mock".into(),
                messages: messages.clone(),
                tools: vec![serde_json::json!({
                    "name": "echo",
                    "description": "Echoes back the provided message.",
                })],
            };
            let resp = block_on(backend.complete(req));
            match resp {
                Ok(r) => {
                    for call in r.tool_calls {
                        if call.name == "echo" {
                            let args: EchoArgs = serde_json::from_value(call.args)
                                .expect("EchoArgs should parse from mock LLM call");
                            let out = <EchoTool as Tool>::invoke(
                                &EchoTool,
                                &ToolContext::default(),
                                args,
                            )
                            .expect("EchoTool invoke should succeed in demo");
                            tracing::info!(
                                target: "gearx::demo::agent",
                                "cycle={} tool_output={}",
                                cycle, out.echoed,
                            );

                            // Record the (assistant tool_call, tool result) pair
                            // so subsequent LLM calls see the history. This is
                            // what makes a multi-turn tool loop round-trip.
                            messages.push(Message {
                                role: "assistant".into(),
                                content: String::new(),
                                tool_call_id: None,
                                name: Some(call.name.clone()),
                            });
                            messages.push(Message {
                                role: "tool".into(),
                                content: out.echoed.clone(),
                                tool_call_id: call.id.clone(),
                                name: None,
                            });

                            invocations += 1;
                            turns += 1;
                        }
                    }
                }
                Err(e) => {
                    tracing::warn!(target: "gearx::demo::agent", "backend error: {e}");
                }
            }
        }

        // Tick the schedule so future systems (e.g. future cooldowns) can run.
        schedule.run(&mut world);
    }

    AgentLoopReport { cycles: n_cycles, tool_invocations: invocations, turns }
}

/// Build the same `AgentBundle` used by the mock loop. Public so the
/// `real_agent_loop` (Plan 2 / Task 2.10, gated by `agent-openai`) can share it.
#[allow(dead_code)]
pub fn build_demo_bundle() -> AgentBundle {
    AgentBundle::new(
        AgentId::new("demo.guide"),
        Persona::new("Guide")
            .with_backstory("A test NPC for the demo Agent loops.")
            .with_system_prompt("You always call the `echo` tool when asked to greet."),
    )
    .with_trigger(DecisionTrigger::default()
        .with_interval(std::time::Duration::from_millis(50))
        .with_event_cooldown(std::time::Duration::from_millis(20))
        .on(EventKind::PlayerSpoken))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agent_loop_invokes_echo_tool_at_least_once() {
        // 6 cycles, the first + third MockBackend replies contain a tool_call,
        // so we expect at least 2 invocations (the second is a no-tool reply).
        let report = run(6);
        assert_eq!(report.cycles, 6);
        assert!(
            report.tool_invocations >= 1,
            "EchoTool should have been invoked at least once (got {})",
            report.tool_invocations
        );
    }

    #[test]
    fn agent_loop_records_at_least_one_multi_turn() {
        // Plan 3 / Task 3.4: a "turn" is a successful (assistant tool_call,
        // tool result) pair. With 6 cycles and 2 of 3 scripted replies
        // containing a tool_call, we expect turns >= 1.
        let report = run(6);
        assert_eq!(report.cycles, 6);
        assert!(report.tool_invocations >= 1, "got {}", report.tool_invocations);
        assert!(report.turns >= 1, "got {}", report.turns);
        // turns should equal tool_invocations in this scripted demo
        assert_eq!(report.turns, report.tool_invocations);
    }
}
