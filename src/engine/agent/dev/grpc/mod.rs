//! gRPC EngineHost transport (Plan 6).
//!
//! The full server/client skeleton is wired in Task 6.6+. This
//! module exists in Task 6.5 so the `pub mod grpc;` declaration
//! in `dev/mod.rs` resolves and the `error` mapper can be reached
//! by future gRPC code.

#[cfg(feature = "agent-grpc")]
pub mod error;
