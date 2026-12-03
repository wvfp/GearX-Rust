//! Dev host subsystem (Plan 4).
//!
//! Provides the wire protocol, in-process `EngineHostServer`, a typed
//! `EngineHostClient` used by the TUI binary, and the `App` state machine
//! the binary drives.

pub mod app;
pub mod client;
#[cfg(feature = "agent-grpc")]
pub mod grpc;
pub mod protocol;
pub mod server;

pub use server::HostState;
