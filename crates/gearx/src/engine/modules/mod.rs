//! Built-in and optional Modules. Each submodule is one `impl Module`.
//! The directory structure mirrors the spec's §3.2 Linux-layered tree.

pub mod noop_module;
pub mod ecs_bevy;
pub mod render_wgpu;
pub mod agent_runtime;
#[cfg(feature = "agent-openai")]
pub mod openai_backend;
#[cfg(feature = "agent-anthropic")]
pub mod anthropic_backend;
#[cfg(feature = "agent-wasm")]
pub mod wasm_loader;
