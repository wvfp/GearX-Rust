//! Plan 1 / Task 1.10: EchoTool — a typed `Tool` used by the one-Agent demo.
//!
//! The Agent's LLM (MockBackend) returns a `ToolCall { name: "echo", args: { message } }`.
//! The runtime dispatches the call to this tool and prints the echoed message.

use serde::{Deserialize, Serialize};

use gearx::engine::kernel::agent_core::error::AgentError;
use gearx::engine::kernel::agent_core::tool::{Tool, ToolContext};
use gearx::engine::kernel::module::Permission;

#[derive(Debug, Clone, Deserialize)]
pub struct EchoArgs {
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct EchoOutput {
    pub echoed: String,
}

pub struct EchoTool;

impl Tool for EchoTool {
    type Args = EchoArgs;
    type Output = EchoOutput;

    fn name(&self) -> &'static str { "echo" }
    fn description(&self) -> &'static str { "Echoes back the provided message." }
    fn permission(&self) -> Permission { Permission::WorldRead }

    fn schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "message": { "type": "string", "description": "Text to echo back" }
            },
            "required": ["message"]
        })
    }

    fn invoke(&self, _ctx: &ToolContext, args: Self::Args) -> Result<Self::Output, AgentError> {
        tracing::info!(target: "gearx::demo::echo", "EchoTool invoked: {}", args.message);
        Ok(EchoOutput { echoed: format!("echo:{}", args.message) })
    }
}
