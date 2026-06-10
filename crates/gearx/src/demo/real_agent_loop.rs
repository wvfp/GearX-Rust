//! Optional real-backend Agent loop. Activated by the `agent-openai` feature
//! AND the presence of `OPENAI_API_KEY`. Falls back silently to `None` when
//! either is missing so the demo binary never crashes on dev machines.

#![cfg(feature = "agent-openai")]

use std::sync::Arc;

use bevy_ecs::prelude::*;
use bevy_ecs::schedule::Schedule;

use gearx::engine::kernel::agent_core::tool::ToolContext;
use gearx::engine::kernel::agent_core::{LlmBackend, LlmRequest, Message, Tool};
use gearx::engine::modules::agent_runtime::{AgentState, DecisionTrigger};
use gearx::engine::modules::openai_backend::auth::OpenAIAuth;
use gearx::engine::modules::openai_backend::backend::OpenAIBackend;
use gearx::engine::modules::openai_backend::endpoint::OpenAIEndpoint;

use super::agent_loop::{build_demo_bundle, AgentLoopReport};
use super::echo_tool::{EchoArgs, EchoTool};

/// Run the real LLM agent loop. Returns `None` if the env has no API key.
pub fn run_if_configured(n_cycles: u32) -> Option<AgentLoopReport> {
    let auth = OpenAIAuth::from_env_or(None).ok()?;
    let endpoint = OpenAIEndpoint::openai_default();
    let backend = OpenAIBackend::new(endpoint, auth);
    let backend: Arc<dyn LlmBackend> = Arc::new(backend);

    let mut world = World::new();
    let mut schedule = Schedule::default();
    world.spawn(build_demo_bundle().into_components());

    let mut invocations: u32 = 0;
    let model = std::env::var("OPENAI_MODEL").unwrap_or_else(|_| "gpt-4o-mini".into());
    let mut messages: Vec<Message> = vec![Message {
        role: "system".into(),
        content: "You always call the `echo` tool when asked to greet.".into(),
        tool_call_id: None,
        name: None,
    }];
    let mut turns: u32 = 0;

    for cycle in 0..n_cycles {
        let mut should_decide = false;
        {
            let mut q = world.query::<(&AgentState, &mut DecisionTrigger)>();
            for (state, mut trigger) in q.iter_mut(&mut world) {
                if state.is_disabled() { continue; }
                let now = std::time::Instant::now();
                if trigger.should_fire(now) {
                    should_decide = true;
                    trigger.mark_decided(now);
                }
            }
        }
        if should_decide {
            messages.push(Message {
                role: "user".into(),
                content: format!("cycle {cycle}: please call the echo tool"),
                tool_call_id: None,
                name: None,
            });
            let req = LlmRequest {
                model: model.clone(),
                messages: messages.clone(),
                tools: vec![serde_json::json!({
                    "name": "echo",
                    "description": "Echoes back the provided message.",
                    "parameters": {
                        "type": "object",
                        "properties": {
                            "message": { "type": "string" }
                        },
                        "required": ["message"]
                    }
                })],
            };
            // We can't block_on() in async context; spawn a tiny tokio runtime
            // for this single call. The `OpenAIBackend::complete` is async.
            let resp = {
                let backend = backend.clone();
                let req = req;
                let res = std::thread::spawn(move || {
                    let rt = tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                        .expect("tokio runtime builds");
                    rt.block_on(backend.complete(req))
                })
                .join()
                .ok()?;
                res
            };
            match resp {
                Ok(r) => {
                    for call in r.tool_calls {
                        if call.name == "echo" {
                            let args: EchoArgs = serde_json::from_value(call.args).ok()?;
                            let out = <EchoTool as Tool>::invoke(
                                &EchoTool,
                                &ToolContext::default(),
                                args,
                            )
                            .ok()?;
                            tracing::info!(
                                target: "gearx::demo::agent",
                                "real cycle={} echoed={}",
                                cycle, out.echoed,
                            );

                            // Record (assistant tool_call, tool result) pair.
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
                    tracing::warn!(target: "gearx::demo::agent", "real backend error: {e}");
                    return None;
                }
            }
        }
        schedule.run(&mut world);
    }
    Some(AgentLoopReport { cycles: n_cycles, tool_invocations: invocations, turns })
}
