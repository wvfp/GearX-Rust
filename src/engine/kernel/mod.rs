//! GearX-Pro Kernel
//!
//! The kernel is the small, stable core of the engine. It contains:
//! - The Module trait, HostEnv, ModuleRegistry, ModuleManifest (the loader)
//! - Cross-platform abstractions (ipc, path, process, tty, app_data)
//! - Agent **pure traits** (no implementations)
//!
//! All concrete functionality lives in `engine::modules::*` as `impl Module`.
//! This mirrors Linux: `vmlinux` + loadable `.ko`.

#![deny(unsafe_code)]

pub mod module;
pub mod platform;
pub mod agent_core;
