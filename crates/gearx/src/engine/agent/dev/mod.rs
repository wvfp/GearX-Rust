//! Dev host subsystem (Plan 4).
//!
//! Provides the wire protocol, in-process `EngineHostServer`, a typed
//! `EngineHostClient` used by the TUI binary, and the `App` state machine
//! the binary drives.

pub mod protocol;
pub mod server;
pub mod client;
pub mod app;
#[cfg(feature = "agent-grpc")]
pub mod grpc;

pub use server::HostState;
