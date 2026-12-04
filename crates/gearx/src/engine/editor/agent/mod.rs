//! E1.10 — in-editor agent: protocol, tool layer, backend and panel.
//!
//! The tool layer is editor-local and synchronous; it does not depend
//! on `agent-module` / the kernel agent stack.

pub mod backend;
pub mod host;
pub mod panel;
pub mod protocol;
pub mod screenshot;
pub mod tools;

pub use backend::{EditorAgentBackend, RuleBasedBackend};
pub use host::{EngineHostCore, WritePolicy};
pub use panel::{can_accept_input, AgentPanel};
pub use tools::{
    EditorContext, EditorTool, EditorToolRegistry, HostRequest, PlayCommand, ToolError,
};
