//! Full-session E2E test for the gRPC EngineHost transport (Plan 6).
//!
//! Builds a `HostState` with a `MockBackend` + `EchoTool`, spawns the
//! gRPC server, and drives the full session through `EngineHostGrpcClient`:
//! ListAgents → ListTools → Prompt (tool) → Prompt (text) → Reset → Bye.

#![cfg(feature = "agent-grpc")]

use std::sync::Arc;

use gearx::engine::agent::dev::grpc::client::EngineHostGrpcClient;
use gearx::engine::agent::dev::grpc::server;
use gearx::engine::agent::dev::protocol::AgentSummary;
use gearx::engine::agent::dev::protocol::ToolSummary;
use gearx::engine::agent::dev::HostState;
use gearx::engine::kernel::agent_core::backend::{
    BackendRegistry, LlmBackend, LlmResponse, MockBackend, ToolCall,
};
use gearx::engine::kernel::agent_core::tool::ToolRegistry;
use gearx::engine::kernel::module::Permission;

/// Spawn the gRPC server on a random port and return the address.
async fn spawn_server(state: Arc<HostState>) -> std::net::SocketAddr {
    let probe = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .unwrap();
    let addr = probe.local_addr().unwrap();
    drop(probe);

    tokio::spawn(async move {
        let _ = server::serve(state, addr).await;
    });
    addr
}

/// Connect with retries (up to 1 s).
async fn connect(addr: std::net::SocketAddr) -> EngineHostGrpcClient {
    for i in 0..20usize {
        match EngineHostGrpcClient::connect(addr).await {
            Ok(c) => return c,
            Err(_) if i < 19 => {
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            }
            Err(e) => panic!("connect to {addr} failed: {e}"),
        }
    }
    unreachable!()
}

#[tokio::test]
async fn grpc_e2e_full_session() {
    // -- Fixture: EchoTool with a 2-response script. --
    #[derive(serde::Deserialize)]
    struct EchoArgs {
        message: String,
    }
    #[derive(serde::Serialize)]
    struct EchoOut {
        echoed: String,
    }

    let mock: Arc<MockBackend> = Arc::new(MockBackend::new(vec![
        // Turn 1: tool call.
        LlmResponse {
            content: String::new(),
            tool_calls: vec![ToolCall {
                name: "echo".into(),
                args: serde_json::json!({"message": "hello e2e"}),
                id: Some("call_e2e_1".into()),
            }],
        },
        // Turn 2: plain text reply.
        LlmResponse {
            content: "goodbye from E2E!".into(),
            tool_calls: vec![],
        },
    ]));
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

    let mut state = HostState::new(backends, tools, "mock");
    state.agents = vec![AgentSummary {
        id: "guide".into(),
        name: "Guide".into(),
        backstory: "E2E test agent".into(),
    }];
    state.tools = vec![ToolSummary {
        name: "echo".into(),
        description: "echo back".into(),
        owner_agent: Some("guide".into()),
    }];
    let state = Arc::new(state);

    // -- Start server. --
    let addr = spawn_server(state.clone()).await;
    let mut client = connect(addr).await;

    // -- 1. ListAgents. --
    let agents = client.list_agents().await.unwrap();
    assert_eq!(agents.len(), 1);
    assert_eq!(agents[0].id, "guide");

    // -- 2. ListTools. --
    let tools = client.list_tools().await.unwrap();
    assert_eq!(tools.len(), 1);
    assert_eq!(tools[0].name, "echo");

    // -- 3. Prompt (tool call path). --
    let events = client.prompt_collect("guide", "call echo").await.unwrap();
    assert!(
        events.len() >= 3,
        "expected ≥3 events (ToolCall+ToolResult+Done), got {}",
        events.len()
    );
    assert!(
        matches!(events[0].body, Some(gearx::engine::agent::dev::grpc::event::Body::ToolCall(_))),
        "first event should be ToolCall"
    );
    let last = events.last().unwrap();
    assert!(
        matches!(&last.body, Some(gearx::engine::agent::dev::grpc::event::Body::Done(d)) if d.reason == "tool_calls"),
        "stream should end with Done(tool_calls)"
    );

    // -- 4. Prompt (text-only path). --
    let events = client.prompt_collect("guide", "bye").await.unwrap();
    assert!(events.len() >= 2);
    let text_event = events
        .iter()
        .find(|e| matches!(e.body, Some(gearx::engine::agent::dev::grpc::event::Body::TextDelta(_))));
    assert!(text_event.is_some(), "expected a TextDelta event");
    let last = events.last().unwrap();
    assert!(
        matches!(&last.body, Some(gearx::engine::agent::dev::grpc::event::Body::Done(d)) if d.reason == "stop"),
        "stream should end with Done(stop)"
    );

    // -- 5. Reset. --
    client.reset("guide").await.unwrap();

    // -- 6. Bye. --
    client.bye().await.unwrap();
}
