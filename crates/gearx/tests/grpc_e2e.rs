//! Full-session E2E test for the gRPC EngineHost transport (Plan 6).
//!
//! Mirrors the demo's `HostState` setup (`MockBackend` + `EchoTool` + a
//! single Agent) and walks the full session through the typed gRPC
//! client: `ListAgents` → `ListTools` → `Prompt` (collect events) →
//! `Reset` → `Bye`.

#![cfg(feature = "agent-grpc")]

use std::net::SocketAddr;
use std::sync::Arc;

use gearx::engine::agent::dev::grpc::client::EngineHostGrpcClient;
use gearx::engine::agent::dev::grpc::server;
use gearx::engine::agent::dev::protocol::{AgentSummary, ToolSummary};
use gearx::engine::agent::dev::HostState;
use gearx::engine::kernel::agent_core::backend::{
    BackendRegistry, LlmBackend, LlmResponse, MockBackend, ToolCall,
};
use gearx::engine::kernel::agent_core::tool::ToolRegistry;
use gearx::engine::kernel::module::Permission;

/// Build a `HostState` mirroring `demo::engine_host::build_demo_state`
/// (a single Agent + `echo` Tool + a 2-response MockBackend script).
fn build_host_state() -> Arc<HostState> {
    let mock: Arc<MockBackend> = Arc::new(MockBackend::new(vec![
        LlmResponse {
            content: "I'll echo back.".into(),
            tool_calls: vec![ToolCall {
                name: "echo".into(),
                args: serde_json::json!({ "message": "hello from host" }),
                id: Some("call_host_1".into()),
            }],
        },
        LlmResponse {
            content: "(no tool call this time)".into(),
            tool_calls: vec![],
        },
    ]));
    let mut backends = <BackendRegistry as Default>::default();
    backends.register("mock", mock as Arc<dyn LlmBackend>);

    let mut tools = ToolRegistry::default();
    tools.register_fn::<_, EchoArgs, EchoOut>(
        "echo",
        "Echoes back the provided message.",
        Permission::WorldRead,
        serde_json::json!({"type": "object"}),
        |args: EchoArgs| {
            Ok(EchoOut {
                echoed: format!("echo:{}", args.message),
            })
        },
    );

    let state = HostState::new(backends, tools, "mock")
        .with_agents(vec![AgentSummary {
            id: "demo.guide".into(),
            name: "Guide".into(),
            backstory: "A test NPC for the GearX demo.".into(),
        }])
        .with_tools(vec![ToolSummary {
            name: "echo".into(),
            description: "Echoes back the provided message.".into(),
            owner_agent: Some("demo.guide".into()),
        }]);
    Arc::new(state)
}

#[derive(serde::Deserialize)]
struct EchoArgs {
    message: String,
}
#[derive(serde::Serialize)]
struct EchoOut {
    echoed: String,
}

/// Probe a free port, drop the probe, then spawn the gRPC server on
/// that port. Mirrors the demo's `spawn_grpc` pattern.
async fn spawn_test_server(state: Arc<HostState>) -> SocketAddr {
    let probe = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind probe");
    let addr = probe.local_addr().expect("probe local_addr");
    drop(probe);

    tokio::spawn(async move {
        let _ = server::serve(state, addr).await;
    });
    // Give tonic a moment to bind its listener before the client connects.
    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    addr
}

#[tokio::test]
async fn grpc_e2e_full_session() {
    let state = build_host_state();
    let addr = spawn_test_server(state).await;

    let mut client = EngineHostGrpcClient::connect(addr)
        .await
        .expect("connect to gRPC server");

    // 1. ListAgents.
    let agents = client.list_agents().await.expect("list_agents");
    assert!(!agents.is_empty(), "expected at least one agent");

    // 2. ListTools — must include the echo tool.
    let tools = client.list_tools().await.expect("list_tools");
    assert!(
        tools.iter().any(|t| t.name == "echo"),
        "echo tool should be listed, got: {:?}",
        tools.iter().map(|t| &t.name).collect::<Vec<_>>(),
    );

    // 3. Prompt — collect the full stream and assert it ends with Done.
    let first_agent = &agents[0].id;
    let events = client
        .prompt_collect(first_agent, "hello, echo me")
        .await
        .expect("prompt_collect");
    assert!(
        !events.is_empty(),
        "expected at least one event from a prompt"
    );
    let last = events.last().expect("non-empty events");
    assert!(
        matches!(
            last.body,
            Some(gearx::engine::agent::dev::grpc::event::Body::Done(_))
        ),
        "the stream must terminate with a Done body, got: {:?}",
        last.body,
    );

    // 4. Reset.
    client.reset(first_agent).await.expect("reset");

    // 5. Bye.
    client.bye().await.expect("bye");
}
