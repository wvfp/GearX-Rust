//! `EngineHostServer`: in-process TCP server speaking the `protocol` codec.
//!
//! The server is owned by the Engine process (or a stand-alone harness in
//! tests). It exposes registered Agents and Tools, drives `Prompt` requests
//! through the configured LLM backend, and emits streamed events back to
//! the client.

use std::collections::HashMap;
use std::sync::Arc;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::{mpsc, Mutex};

use crate::engine::agent::dev::protocol::{
    decode_frame, encode_frame, AgentSummary, HostCommand, HostEvent, ToolSummary,
};
use crate::engine::kernel::agent_core::backend::{BackendRegistry, LlmRequest, Message};
use crate::engine::kernel::agent_core::tool::ToolRegistry;
use crate::engine::kernel::platform::ipc::IpcError;

/// Channel buffer size used by `HostState::dispatch` and its consumers.
const DISPATCH_CHANNEL_CAPACITY: usize = 8;

/// Per-process state the server needs to answer commands.
pub struct HostState {
    pub agents: Vec<AgentSummary>,
    pub tools: Vec<ToolSummary>,
    pub backends: BackendRegistry,
    /// Per-agent `Tool` registry. Prompt uses this to resolve `ToolCall.name`.
    pub tool_registry: ToolRegistry,
    /// Per-agent conversation history (one entry per `Prompt`).
    pub histories: Mutex<HashMap<String, Vec<Message>>>,
    /// Default model name sent to the backend.
    pub default_model: String,
}

impl HostState {
    pub fn new(backends: BackendRegistry, tool_registry: ToolRegistry, default_model: impl Into<String>) -> Self {
        Self {
            agents: Vec::new(),
            tools: Vec::new(),
            backends,
            tool_registry,
            histories: Mutex::new(HashMap::new()),
            default_model: default_model.into(),
        }
    }

    pub fn with_agents(mut self, agents: Vec<AgentSummary>) -> Self {
        self.agents = agents;
        self
    }

    pub fn with_tools(mut self, tools: Vec<ToolSummary>) -> Self {
        self.tools = tools;
        self
    }

    /// Run a single `HostCommand` and stream the resulting `HostEvent`s into
    /// `tx` until the command is fully handled (Done / Bye / Error) or the
    /// receiver is dropped.
    ///
    /// This is the shared command-handling core used by both the JSON/TCP
    /// server and (future) gRPC server. Transports should spawn this method
    /// on a background task and consume the channel to serialize events
    /// onto their own wire format.
    pub async fn dispatch(
        &self,
        cmd: HostCommand,
        tx: mpsc::Sender<HostEvent>,
    ) {
        match cmd {
            HostCommand::ListAgents => {
                let _ = tx
                    .send(HostEvent::Agents {
                        items: self.agents.clone(),
                    })
                    .await;
            }
            HostCommand::ListTools => {
                let _ = tx
                    .send(HostEvent::Tools {
                        items: self.tools.clone(),
                    })
                    .await;
            }
            HostCommand::Reset { agent_id } => {
                self.histories.lock().await.remove(&agent_id);
                let _ = tx
                    .send(HostEvent::Done {
                        reason: "reset".into(),
                    })
                    .await;
            }
            HostCommand::Prompt { agent_id, text } => {
                self.run_prompt(agent_id, text, tx).await;
            }
            HostCommand::Shutdown => {
                let _ = tx.send(HostEvent::Bye).await;
            }
        }
    }

    /// Run one full `Prompt` cycle against the configured backend and tool
    /// registry. Streams events into `tx` in the order: `TextDelta` (if any)
    /// → `ToolCall` (per call) → `ToolResult` (per call) → `Done`.
    ///
    /// History is updated so the next prompt for the same agent sees the
    /// (user, assistant, tool_result) tuples.
    async fn run_prompt(
        &self,
        agent_id: String,
        text: String,
        tx: mpsc::Sender<HostEvent>,
    ) {
        // Resolve a backend. We always use the *current default* so the user
        // can swap implementations (mock vs real) without restarting the host.
        let backend = match self.backends.current_default() {
            Some(b) => b,
            None => {
                let _ = tx
                    .send(HostEvent::Error {
                        message: "no LLM backend registered".into(),
                    })
                    .await;
                return;
            }
        };

        // Fetch the per-agent history (cloning into a local Vec so we can
        // mutate freely). We then push the user message into BOTH the local
        // copy and the persisted map.
        let mut history = {
            let h = self.histories.lock().await;
            h.get(&agent_id).cloned().unwrap_or_default()
        };
        history.push(Message {
            role: "user".into(),
            content: text,
            tool_call_id: None,
            name: None,
        });

        // Build the request once. The LlmRequest.tools field is JSON, so we
        // pass an empty vec when no tools are registered.
        let tools_json: Vec<serde_json::Value> = self
            .tools
            .iter()
            .map(|t| {
                serde_json::json!({
                    "name": t.name,
                    "description": t.description,
                })
            })
            .collect();
        let req = LlmRequest {
            model: self.default_model.clone(),
            messages: history.clone(),
            tools: tools_json,
        };

        let resp = match backend.complete(req).await {
            Ok(r) => r,
            Err(e) => {
                let _ = tx
                    .send(HostEvent::Error {
                        message: format!("backend error: {e}"),
                    })
                    .await;
                return;
            }
        };

        // Track how many events we've pushed so far so that auto-generated
        // tool-call ids (when the LLM doesn't provide one) keep the same
        // numbering scheme the free-function dispatch used to produce.
        let mut events_pushed: usize = 0;
        if !resp.content.is_empty() {
            let _ = tx
                .send(HostEvent::TextDelta {
                    content: resp.content.clone(),
                })
                .await;
            events_pushed += 1;
        }

        // Walk the tool calls. For each one we look it up in the tool registry,
        // invoke it, and emit the corresponding events.
        let mut tool_results: Vec<(String, String, serde_json::Value)> = Vec::new();
        for call in &resp.tool_calls {
            let id = call
                .id
                .clone()
                .unwrap_or_else(|| format!("call_{}", events_pushed));
            let _ = tx
                .send(HostEvent::ToolCall {
                    id: id.clone(),
                    name: call.name.clone(),
                    args: call.args.clone(),
                })
                .await;
            events_pushed += 1;
            match self.tool_registry.get(&call.name) {
                Some(tool) => match tool.invoke_json(call.args.clone()) {
                    Ok(out) => {
                        let content = serde_json::to_string(&out)
                            .unwrap_or_else(|_| "<unprintable>".into());
                        let _ = tx
                            .send(HostEvent::ToolResult {
                                id: id.clone(),
                                name: call.name.clone(),
                                content: content.clone(),
                            })
                            .await;
                        events_pushed += 1;
                        tool_results.push((id, call.name.clone(), out));
                    }
                    Err(e) => {
                        let msg = format!("tool error: {e}");
                        let _ = tx
                            .send(HostEvent::ToolResult {
                                id: id.clone(),
                                name: call.name.clone(),
                                content: msg.clone(),
                            })
                            .await;
                        events_pushed += 1;
                        tool_results.push((
                            id,
                            call.name.clone(),
                            serde_json::Value::String(msg),
                        ));
                    }
                },
                None => {
                    let msg = format!("tool not found: {}", call.name);
                    let _ = tx
                        .send(HostEvent::ToolResult {
                            id: id.clone(),
                            name: call.name.clone(),
                            content: msg.clone(),
                        })
                        .await;
                    events_pushed += 1;
                    tool_results.push((
                        id,
                        call.name.clone(),
                        serde_json::Value::String(msg),
                    ));
                }
            }
        }

        // Persist the turn. For multi-turn tool loops the (assistant + tool
        // result) pairs go into history so the next prompt sees them.
        {
            let mut h = self.histories.lock().await;
            let last_user = history
                .last()
                .map(|m| m.content.clone())
                .unwrap_or_default();
            h.entry(agent_id.clone()).or_default().push(Message {
                role: "user".into(),
                content: last_user,
                tool_call_id: None,
                name: None,
            });
            if !resp.tool_calls.is_empty() {
                h.entry(agent_id.clone()).or_default().push(Message {
                    role: "assistant".into(),
                    content: resp.content.clone(),
                    tool_call_id: None,
                    name: Some(
                        resp.tool_calls
                            .first()
                            .map(|c| c.name.clone())
                            .unwrap_or_default(),
                    ),
                });
                for (id, _name, out) in &tool_results {
                    let content = serde_json::to_string(out)
                        .unwrap_or_else(|_| "<unprintable>".into());
                    h.entry(agent_id.clone()).or_default().push(Message {
                        role: "tool".into(),
                        content,
                        tool_call_id: Some(id.clone()),
                        name: None,
                    });
                }
            }
        }

        let reason = if resp.tool_calls.is_empty() {
            "stop"
        } else {
            "tool_calls"
        };
        let _ = tx
            .send(HostEvent::Done {
                reason: reason.into(),
            })
            .await;
    }
}

/// Serve exactly one client connection. Returns when the client disconnects,
/// the peer sends `Shutdown`, or an IO error occurs.
pub async fn serve(listener: TcpListener, state: Arc<HostState>) -> Result<(), IpcError> {
    let (mut stream, _peer) = listener.accept().await?;
    let mut buf: Vec<u8> = Vec::new();
    let mut tmp = [0u8; 4096];
    loop {
        let n = stream.read(&mut tmp).await?;
        if n == 0 {
            // Peer closed.
            return Ok(());
        }
        buf.extend_from_slice(&tmp[..n]);

        loop {
            // Try to parse one frame. If the buffer doesn't yet contain a full
            // frame, we go back to reading from the socket.
            let value = match decode_frame(&buf) {
                Ok((v, consumed)) => {
                    buf.drain(..consumed);
                    v
                }
                // `decode_frame` only returns `Closed`. Anything else is also
                // a close-the-loop condition for the inner parser.
                Err(_) => break,
            };
            let cmd: HostCommand = serde_json::from_value(value)
                .map_err(|_| IpcError::Closed)?;

            // Drive the command through the shared `HostState::dispatch`
            // core. The dispatch task is spawned so events stream as
            // they're produced; the JSON server is just a wire adapter
            // that turns the channel into length-prefixed JSON frames.
            let (tx, mut rx) = mpsc::channel::<HostEvent>(DISPATCH_CHANNEL_CAPACITY);
            let state_for_dispatch = state.clone();
            tokio::spawn(async move {
                state_for_dispatch.dispatch(cmd, tx).await;
            });

            // Drain the dispatch channel. `Bye` is the terminal marker for
            // the `Shutdown` command and closes the connection; any other
            // command ends when the spawned task drops its `tx`.
            while let Some(event) = rx.recv().await {
                let is_bye = matches!(event, HostEvent::Bye);
                let frame = encode_frame(
                    &serde_json::to_value(&event).expect("serialize event"),
                );
                stream.write_all(&frame).await?;
                stream.flush().await?;
                if is_bye {
                    return Ok(());
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::agent::dev::protocol::{encode_frame, HostEvent};
    use crate::engine::kernel::agent_core::backend::{
        BackendRegistry, LlmBackend, LlmResponse, MockBackend, ToolCall,
    };
    use crate::engine::kernel::agent_core::tool::ToolRegistry;
    use crate::engine::kernel::module::Permission;
    use crate::engine::kernel::platform::ipc::bind_loopback;
    use std::net::SocketAddr;
    use tokio::net::TcpStream;

    fn empty_state() -> Arc<HostState> {
        Arc::new(HostState::new(
            <BackendRegistry as Default>::default(),
            ToolRegistry::default(),
            "mock",
        ))
    }

    async fn spawn_server(state: Arc<HostState>) -> SocketAddr {
        let (listener, addr) = bind_loopback("127.0.0.1:0").await.unwrap();
        tokio::spawn(async move {
            let _ = serve(listener, state).await;
        });
        // Give the accept loop a tick to start so the test client doesn't
        // race against `bind` / `accept`.
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        addr
    }

    /// Minimal async client: read one length-delimited frame from the stream.
    async fn read_frame(stream: &mut TcpStream) -> serde_json::Value {
        let mut hdr = [0u8; 4];
        stream.read_exact(&mut hdr).await.unwrap();
        let len = u32::from_be_bytes(hdr) as usize;
        let mut body = vec![0u8; len];
        stream.read_exact(&mut body).await.unwrap();
        serde_json::from_slice(&body).unwrap()
    }

    async fn write_frame(stream: &mut TcpStream, v: &serde_json::Value) {
        let frame = encode_frame(v);
        stream.write_all(&frame).await.unwrap();
        stream.flush().await.unwrap();
    }

    #[tokio::test]
    async fn list_agents_returns_empty_items() {
        let addr = spawn_server(empty_state()).await;
        let mut s = TcpStream::connect(addr).await.unwrap();
        write_frame(
            &mut s,
            &serde_json::json!({"type": "list_agents"}),
        )
        .await;
        let v = read_frame(&mut s).await;
        assert_eq!(v["type"], "agents");
        assert!(v["items"].as_array().unwrap().is_empty());
    }

    #[tokio::test]
    async fn list_agents_returns_registered_agents() {
        let mut state = HostState::new(
            <BackendRegistry as Default>::default(),
            ToolRegistry::default(),
            "mock",
        );
        state.agents = vec![
            AgentSummary {
                id: "guide".into(),
                name: "Guide".into(),
                backstory: "help".into(),
            },
            AgentSummary {
                id: "trickster".into(),
                name: "Trickster".into(),
                backstory: "playful".into(),
            },
        ];
        let addr = spawn_server(Arc::new(state)).await;
        let mut s = TcpStream::connect(addr).await.unwrap();
        write_frame(&mut s, &serde_json::json!({"type": "list_agents"})).await;
        let v = read_frame(&mut s).await;
        assert_eq!(v["type"], "agents");
        let items = v["items"].as_array().unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0]["id"], "guide");
        assert_eq!(items[1]["name"], "Trickster");
    }

    #[tokio::test]
    async fn list_tools_returns_empty_items() {
        let addr = spawn_server(empty_state()).await;
        let mut s = TcpStream::connect(addr).await.unwrap();
        write_frame(&mut s, &serde_json::json!({"type": "list_tools"})).await;
        let v = read_frame(&mut s).await;
        assert_eq!(v["type"], "tools");
        assert!(v["items"].as_array().unwrap().is_empty());
    }

    #[tokio::test]
    async fn reset_clears_history_and_replies_done() {
        let state = empty_state();
        // Seed a history entry.
        state
            .histories
            .lock()
            .await
            .insert("guide".into(), vec![Message {
                role: "user".into(),
                content: "hi".into(),
                tool_call_id: None,
                name: None,
            }]);
        let addr = spawn_server(state.clone()).await;
        let mut s = TcpStream::connect(addr).await.unwrap();
        write_frame(
            &mut s,
            &serde_json::json!({"type": "reset", "agent_id": "guide"}),
        )
        .await;
        let v = read_frame(&mut s).await;
        assert_eq!(v["type"], "done");
        assert_eq!(v["reason"], "reset");
        assert!(state.histories.lock().await.get("guide").is_none());
    }

    #[tokio::test]
    async fn shutdown_replies_bye_and_closes() {
        let addr = spawn_server(empty_state()).await;
        let mut s = TcpStream::connect(addr).await.unwrap();
        write_frame(&mut s, &serde_json::json!({"type": "shutdown"})).await;
        let v = read_frame(&mut s).await;
        assert_eq!(v["type"], "bye");
        // The server should have closed; a subsequent read returns 0 bytes.
        let mut buf = [0u8; 1];
        let n = tokio::time::timeout(
            std::time::Duration::from_millis(200),
            s.read(&mut buf),
        )
        .await
        .expect("server closed within 200ms")
        .expect("no io error");
        assert_eq!(n, 0);
    }

    #[tokio::test]
    async fn prompt_without_backend_errors() {
        // No `MockBackend` was registered in `empty_state` — Prompt must
        // return an Error event rather than panic or hang.
        let addr = spawn_server(empty_state()).await;
        let mut s = TcpStream::connect(addr).await.unwrap();
        write_frame(
            &mut s,
            &serde_json::json!({"type": "prompt", "agent_id": "guide", "text": "hi"}),
        )
        .await;
        let v = read_frame(&mut s).await;
        assert_eq!(v["type"], "error");
    }

    #[tokio::test]
    async fn prompt_with_mock_emits_text_delta_and_done() {
        // Task 4.5: a `MockBackend` that returns a plain text reply should
        // produce `TextDelta` + `Done("stop")` events, in that order.
        let mock: Arc<MockBackend> = Arc::new(MockBackend::new(vec![LlmResponse {
            content: "Hello!".into(),
            tool_calls: vec![],
        }]));
        let mut backends = <BackendRegistry as Default>::default();
        backends.register("mock", mock as Arc<dyn LlmBackend>);
        let state = Arc::new(HostState::new(backends, ToolRegistry::default(), "mock"));
        let addr = spawn_server(state).await;
        let mut s = TcpStream::connect(addr).await.unwrap();
        write_frame(
            &mut s,
            &serde_json::json!({"type": "prompt", "agent_id": "guide", "text": "hi"}),
        )
        .await;

        // Read 2 frames: TextDelta + Done.
        let f1 = read_frame(&mut s).await;
        let f2 = read_frame(&mut s).await;
        assert_eq!(f1["type"], "text_delta");
        assert_eq!(f1["content"], "Hello!");
        assert_eq!(f2["type"], "done");
        assert_eq!(f2["reason"], "stop");
    }

    #[tokio::test]
    async fn prompt_with_tool_emits_full_stream() {
        // Task 4.5: tool call path. The MockBackend replies with one
        // tool_call; the server emits `TextDelta` (empty skipped) →
        // `ToolCall` → `ToolResult` → `Done("tool_calls")`.
        #[derive(serde::Deserialize)]
        struct EchoArgs { message: String }
        #[derive(serde::Serialize)]
        struct EchoOut { echoed: String }

        let mock: Arc<MockBackend> = Arc::new(MockBackend::new(vec![LlmResponse {
            content: String::new(),
            tool_calls: vec![ToolCall {
                name: "echo".into(),
                args: serde_json::json!({ "message": "hi" }),
                id: Some("call_xyz".into()),
            }],
        }]));
        let mut backends = <BackendRegistry as Default>::default();
        backends.register("mock", mock as Arc<dyn LlmBackend>);

        let mut tools = ToolRegistry::default();
        tools.register_fn::<_, EchoArgs, EchoOut>(
            "echo",
            "echo back",
            Permission::ReadSource,
            serde_json::json!({"type": "object"}),
            |args: EchoArgs| Ok(EchoOut { echoed: format!("echo:{}", args.message) }),
        );

        let state = Arc::new(HostState::new(backends, tools, "mock"));
        let addr = spawn_server(state).await;
        let mut s = TcpStream::connect(addr).await.unwrap();
        write_frame(
            &mut s,
            &serde_json::json!({"type": "prompt", "agent_id": "guide", "text": "call echo"}),
        )
        .await;

        // Stream: ToolCall → ToolResult → Done. (No TextDelta since content
        // is empty.)
        let f1 = read_frame(&mut s).await;
        let f2 = read_frame(&mut s).await;
        let f3 = read_frame(&mut s).await;
        assert_eq!(f1["type"], "tool_call");
        assert_eq!(f1["name"], "echo");
        assert_eq!(f1["id"], "call_xyz");
        assert_eq!(f1["args"]["message"], "hi");
        assert_eq!(f2["type"], "tool_result");
        assert_eq!(f2["id"], "call_xyz");
        assert!(f2["content"].as_str().unwrap().contains("echo:hi"));
        assert_eq!(f3["type"], "done");
        assert_eq!(f3["reason"], "tool_calls");
    }

    #[tokio::test]
    async fn unknown_command_is_treated_as_closed() {
        let addr = spawn_server(empty_state()).await;
        let mut s = TcpStream::connect(addr).await.unwrap();
        // Send a JSON object that doesn't match any HostCommand variant.
        write_frame(&mut s, &serde_json::json!({"type": "no_such"})).await;
        // The server should close the connection.
        let mut buf = [0u8; 1];
        let n = tokio::time::timeout(
            std::time::Duration::from_millis(200),
            s.read(&mut buf),
        )
        .await
        .expect("server closed within 200ms")
        .expect("no io error");
        assert_eq!(n, 0);
    }

    // -- Sanity: LlmRequest shape that the eventual Prompt impl will need. --
    #[test]
    fn llm_request_is_constructable() {
        let _ = LlmRequest {
            model: "mock".into(),
            messages: vec![],
            tools: vec![],
        };
    }

    // -- Plan 4 / Task 4.8: full TUI E2E session over a real TCP loopback.
    // Uses EngineHostClient (not raw TcpStream) so the test exercises the
    // exact same code path the TUI binary does.
    #[tokio::test]
    async fn tui_e2e_full_session() {
        use crate::engine::agent::dev::client::EngineHostClient;
        use crate::engine::kernel::agent_core::LlmBackend;
        use crate::engine::kernel::platform::ipc::TcpLoopbackChannel;

        #[derive(serde::Deserialize)]
        struct EchoArgs { message: String }
        #[derive(serde::Serialize)]
        struct EchoOut { echoed: String }

        // MockBackend scripts two responses: one tool_call, one plain text.
        let mock: Arc<MockBackend> = Arc::new(MockBackend::new(vec![
            LlmResponse {
                content: String::new(),
                tool_calls: vec![ToolCall {
                    name: "echo".into(),
                    args: serde_json::json!({ "message": "hi from E2E" }),
                    id: Some("call_e2e_1".into()),
                }],
            },
            LlmResponse {
                content: "goodbye!".into(),
                tool_calls: vec![],
            },
        ]));
        let mut backends = <BackendRegistry as Default>::default();
        backends.register("mock", mock.clone() as Arc<dyn LlmBackend>);

        let mut tools = ToolRegistry::default();
        tools.register_fn::<_, EchoArgs, EchoOut>(
            "echo",
            "echo back",
            Permission::ReadSource,
            serde_json::json!({"type": "object"}),
            |args: EchoArgs| Ok(EchoOut { echoed: format!("echo:{}", args.message) }),
        );

        let mut state = HostState::new(backends, tools, "mock");
        state.agents = vec![AgentSummary {
            id: "guide".into(),
            name: "Guide".into(),
            backstory: "help".into(),
        }];
        state.tools = vec![ToolSummary {
            name: "echo".into(),
            description: "echo back".into(),
            owner_agent: Some("guide".into()),
        }];
        let state = Arc::new(state);

        let (listener, addr) = bind_loopback("127.0.0.1:0").await.unwrap();
        let state_for_server = state.clone();
        tokio::spawn(async move {
            let _ = serve(listener, state_for_server).await;
        });
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;

        let channel = TcpLoopbackChannel::connect(addr).await.unwrap();
        let mut client = EngineHostClient::connect(channel).await.unwrap();

        // Bootstrap: ListAgents → Agents.
        client.send_command(HostCommand::ListAgents).await.unwrap();
        let ev = client.recv_event().await.unwrap();
        match ev {
            HostEvent::Agents { items } => {
                assert_eq!(items.len(), 1);
                assert_eq!(items[0].id, "guide");
            }
            other => panic!("expected Agents, got {other:?}"),
        }

        // ListTools → Tools.
        client.send_command(HostCommand::ListTools).await.unwrap();
        let ev = client.recv_event().await.unwrap();
        match ev {
            HostEvent::Tools { items } => {
                assert_eq!(items.len(), 1);
                assert_eq!(items[0].name == "echo", true);
            }
            other => panic!("expected Tools, got {other:?}"),
        }

        // Turn 1: Prompt → ToolCall + ToolResult + Done(tool_calls).
        client
            .send_command(HostCommand::Prompt {
                agent_id: "guide".into(),
                text: "hi".into(),
            })
            .await
            .unwrap();
        let ev1 = client.recv_event().await.unwrap();
        let ev2 = client.recv_event().await.unwrap();
        let ev3 = client.recv_event().await.unwrap();
        assert!(matches!(ev1, HostEvent::ToolCall { ref name, .. } if name == "echo"));
        match ev2 {
            HostEvent::ToolResult { name, content, .. } => {
                assert_eq!(name, "echo");
                assert!(content.contains("hi from E2E"));
            }
            other => panic!("expected ToolResult, got {other:?}"),
        }
        assert!(matches!(ev3, HostEvent::Done { ref reason } if reason == "tool_calls"));

        // Turn 2: Prompt → TextDelta + Done(stop).
        client
            .send_command(HostCommand::Prompt {
                agent_id: "guide".into(),
                text: "bye".into(),
            })
            .await
            .unwrap();
        let ev1 = client.recv_event().await.unwrap();
        let ev2 = client.recv_event().await.unwrap();
        assert!(matches!(ev1, HostEvent::TextDelta { ref content } if content == "goodbye!"));
        assert!(matches!(ev2, HostEvent::Done { ref reason } if reason == "stop"));

        // Reset → Done(reset).
        client
            .send_command(HostCommand::Reset { agent_id: "guide".into() })
            .await
            .unwrap();
        let ev = client.recv_event().await.unwrap();
        assert!(matches!(ev, HostEvent::Done { ref reason } if reason == "reset"));

        // Shutdown → Bye, then connection closes.
        client.send_command(HostCommand::Shutdown).await.unwrap();
        let ev = client.recv_event().await.unwrap();
        assert!(matches!(ev, HostEvent::Bye));
    }

    #[derive(serde::Deserialize)]
    struct EchoArgs { message: String }
    #[derive(serde::Serialize)]
    struct EchoOut { echoed: String }
}
