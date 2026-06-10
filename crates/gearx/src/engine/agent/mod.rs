//! Dev host subsystem — TUI-side, gRPC-client side, and dev tooling all
//! live here. The dev host talks to a running Engine process through the
//! `EngineHost` IPC protocol defined in `dev::protocol`.

#[cfg(feature = "agent-dev")]
pub mod dev;
