//! gRPC EngineHost transport (Plan 6).
//!
//! Provides a `tonic`-based server and a typed client that mirror
//! the Plan 4 TCP+JSON EngineHost semantics. Both transports share
//! the same `HostState`; either can be enabled independently.

pub mod client;
pub mod error;
pub mod server;

mod pb {
    tonic::include_proto!("gearx.host.v1");
}

// Re-exported proto types so callers don't have to know about
// the `pb` module.
pub use pb::{
    engine_host_client::EngineHostClient as EngineHostClientProto,
    engine_host_server::{
        EngineHost as EngineHostTrait, EngineHostServer as EngineHostServerProto,
    },
    AgentSummary, ByeRequest, Event, ListAgentsResponse, ListToolsResponse, PromptRequest,
    ResetRequest, ToolSummary,
};

/// Re-export the inner `event` module so callers can pattern-match
/// `Event.body` variants without accessing the private `pb` module.
pub use pb::event;
