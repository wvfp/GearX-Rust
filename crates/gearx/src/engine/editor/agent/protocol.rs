//! E1.10 — agent protocol types (pure data, no egui / no ECS).

use serde_json::Value;

/// One line in the agent transcript.
#[derive(Debug, Clone, PartialEq)]
pub enum AgentMessage {
    User(String),
    Assistant(String),
    ToolCall {
        name: String,
        args: Value,
    },
    ToolResult {
        name: String,
        ok: bool,
        output: Value,
    },
}

impl AgentMessage {
    /// Single-line rendering used by the panel.
    pub fn summary(&self) -> String {
        match self {
            Self::User(text) => format!("You: {text}"),
            Self::Assistant(text) => format!("Agent: {text}"),
            Self::ToolCall { name, args } => format!("→ {name} {args}"),
            Self::ToolResult { name, ok, output } => {
                let status = if *ok { "ok" } else { "error" };
                format!("← {name} [{status}] {output}")
            }
        }
    }
}

/// A tool invocation requested by the backend.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolCallRequest {
    pub name: String,
    pub args: Value,
}

impl ToolCallRequest {
    pub fn new(name: impl Into<String>, args: Value) -> Self {
        Self {
            name: name.into(),
            args,
        }
    }
}

/// Backend output: optional prose plus tool calls to run in order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AgentReply {
    pub text: String,
    pub calls: Vec<ToolCallRequest>,
}

impl AgentReply {
    pub fn text(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            calls: Vec::new(),
        }
    }

    pub fn call(name: impl Into<String>, args: Value) -> Self {
        Self {
            text: String::new(),
            calls: vec![ToolCallRequest::new(name, args)],
        }
    }

    pub fn with_text(mut self, text: impl Into<String>) -> Self {
        self.text = text.into();
        self
    }
}

/// Input handed to [`crate::engine::editor::agent::backend::EditorAgentBackend`].
#[derive(Debug, Clone, PartialEq)]
pub struct AgentRequest {
    pub prompt: String,
    /// Names of the tools the backend may call.
    pub tools: Vec<&'static str>,
}
