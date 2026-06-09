//! `engine_host` — bootstrap helper for the demo binary (Plan 4).
//!
//! When the demo runs with the `agent-dev` feature, this module:
//! 1. Builds a `HostState` from the demo's existing Agent + Tool setup.
//! 2. Spawns a background thread + tokio runtime hosting `EngineHostServer`.
//! 3. Returns the bound address so the demo can print it on stdout.
//!
//! The TUI binary (`gearx-tui`) reads the address and connects to it.

use std::net::SocketAddr;
use std::sync::Arc;

use gearx::engine::agent::dev::protocol::{AgentSummary, ToolSummary};
use gearx::engine::agent::dev::server::{serve, HostState};
use gearx::engine::kernel::agent_core::backend::{
    BackendRegistry, LlmBackend, LlmResponse, MockBackend, ToolCall,
};
use gearx::engine::kernel::agent_core::tool::ToolRegistry;
use gearx::engine::kernel::module::Permission;
use gearx::engine::kernel::platform::ipc::bind_loopback;

use super::echo_tool::EchoTool;

/// Build a `HostState` matching the demo's one-Agent smoke-test setup.
fn build_demo_state() -> Arc<HostState> {
    // One scripted MockBackend (mirrors the agent_loop fixture).
    let mock: Arc<MockBackend> = Arc::new(MockBackend::new(vec![
        LlmResponse {
            content: "I'll echo back.".into(),
            tool_calls: vec![ToolCall {
                name: "echo".into(),
                args: serde_json::json!({ "message": "hello from demo host" }),
                id: Some("call_demo_1".into()),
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
    tools.register(EchoTool);

    let agents = vec![AgentSummary {
        id: "demo.guide".into(),
        name: "Guide".into(),
        backstory: "A test NPC for the GearX demo.".into(),
    }];
    let tool_summaries = vec![ToolSummary {
        name: "echo".into(),
        description: "Echoes back the provided message.".into(),
        owner_agent: Some("demo.guide".into()),
    }];

    let state = HostState::new(backends, tools, "mock")
        .with_agents(agents)
        .with_tools(tool_summaries);
    Arc::new(state)
}

/// Bind a loopback listener, spawn a background thread + tokio runtime
/// hosting `EngineHostServer`, and return the bound address.
pub fn spawn() -> SocketAddr {
    let state = build_demo_state();

    // We need a sync handle to the listener's bound address. Bind it on
    // the current thread, then move the listener into the background
    // runtime.
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("build tokio runtime for EngineHostServer");
    let (listener, addr) = runtime.block_on(bind_loopback("127.0.0.1:0"))
        .expect("bind loopback listener");
    drop(runtime);

    // The server runs on its own dedicated thread + runtime so it can
    // outlive the demo's wgpu-driven event loop.
    let state_for_thread = state.clone();
    std::thread::Builder::new()
        .name("engine-host-server".into())
        .spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("engine-host runtime");
            rt.block_on(async move {
                if let Err(e) = serve(listener, state_for_thread).await {
                    tracing::error!(target: "gearx::demo::host", "server error: {e}");
                }
            });
        })
        .expect("spawn engine-host thread");

    let _ = Permission::ReadSource;

    addr
}

/// Spawn the gRPC EngineHost server on a dedicated thread + tokio runtime
/// (same pattern as the TCP [`spawn`]), returning the bound address.
#[cfg(feature = "agent-grpc")]
pub fn spawn_grpc() -> SocketAddr {
    let state = build_demo_state();
    let addr = {
        let probe = std::net::TcpListener::bind("127.0.0.1:0")
            .expect("gRPC probe bind");
        let addr = probe.local_addr().unwrap();
        drop(probe);
        addr
    };

    let state_for_thread = state.clone();
    std::thread::Builder::new()
        .name("engine-host-grpc".into())
        .spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("engine-host-grpc runtime");
            rt.block_on(async move {
                let _ = gearx::engine::agent::dev::grpc::server::serve(
                    state_for_thread, addr,
                )
                .await;
            });
        })
        .expect("spawn engine-host-grpc thread");

    addr
}
