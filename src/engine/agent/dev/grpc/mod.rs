//! gRPC EngineHost transport (Plan 6).
//!
//! Provides a `tonic`-based server and a typed client that mirror
//! the Plan 4 TCP+JSON EngineHost semantics. Both transports share
//! the same `HostState`; either can be enabled independently.

pub mod client;
pub mod error;
pub mod server;

use pb::*;

// Re-exported proto types so callers don't have to know about
// the `pb` module.
pub use pb::{
    engine_host_client::EngineHostClient as EngineHostClientProto,
    engine_host_server::{EngineHost as EngineHostTrait, EngineHostServer as EngineHostServerProto},
    AgentSummary, Event, ListAgentsResponse, ListToolsResponse, PromptRequest, ResetRequest,
    ByeRequest, ToolSummary,
};

mod pb {
    tonic::include_proto!("gearx_host_v1");
}
