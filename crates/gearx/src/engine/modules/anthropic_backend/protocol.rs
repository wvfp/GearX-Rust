//! Anthropic Messages protocol — request body + content-block stream (Plan 3).
//!
//! Reference: https://docs.anthropic.com/en/api/messages
//!
//! Notable differences from OpenAI:
//!   - System prompt lives at the top level (`body.system`), not in `messages`.
//!   - Tool results are passed back as `tool_result` blocks inside `user` messages.
//!   - Tool use is signaled by `tool_use` content blocks with `input` JSON
//!     accumulated from `input_json_delta` events.

use serde::{Deserialize, Serialize};

use crate::engine::kernel::agent_core::backend::{LlmRequest, LlmResponse, ToolCall};

/// The shape of the request body POSTed to `/v1/messages`.
#[derive(Debug, Clone, Serialize)]
pub struct AnthropicBody {
    pub model: String,
    pub max_tokens: u32,
    pub messages: Vec<AnthropicMessage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tools: Option<Vec<AnthropicTool>>,
    pub stream: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "role", rename_all = "lowercase")]
pub enum AnthropicMessage {
    User { content: String },
    Assistant { content: Vec<AnthropicContent> },
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AnthropicContent {
    Text {
        text: String,
    },
    ToolUse {
        id: String,
        name: String,
        input: serde_json::Value,
    },
    ToolResult {
        tool_use_id: String,
        content: String,
    },
}

#[derive(Debug, Clone, Serialize)]
pub struct AnthropicTool {
    pub name: String,
    pub description: String,
    pub input_schema: serde_json::Value,
}

impl AnthropicBody {
    /// Build an Anthropic body from a kernel-level `LlmRequest`.
    pub fn from_request(req: &LlmRequest, tools_json: &[serde_json::Value]) -> Self {
        let mut system: Option<String> = None;
        let mut messages: Vec<AnthropicMessage> = Vec::new();
        for m in &req.messages {
            match m.role.as_str() {
                "system" => system = Some(m.content.clone()),
                "user" => messages.push(AnthropicMessage::User {
                    content: m.content.clone(),
                }),
                "assistant" => messages.push(AnthropicMessage::Assistant {
                    content: vec![AnthropicContent::Text {
                        text: m.content.clone(),
                    }],
                }),
                "tool" => {
                    // Anthropic expects tool_result blocks inside a user message.
                    let tool_use_id = m.tool_call_id.clone().unwrap_or_default();
                    messages.push(AnthropicMessage::User {
                        content: format!("[tool_result id={tool_use_id}] {}", m.content),
                    });
                }
                other => {
                    // Best-effort fallback: treat as user.
                    let _ = other;
                    messages.push(AnthropicMessage::User {
                        content: m.content.clone(),
                    });
                }
            }
        }
        let tools = if tools_json.is_empty() {
            None
        } else {
            Some(
                tools_json
                    .iter()
                    .map(|t| AnthropicTool {
                        name: t
                            .get("name")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string(),
                        description: t
                            .get("description")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string(),
                        input_schema: t
                            .get("parameters")
                            .cloned()
                            .unwrap_or(serde_json::json!({})),
                    })
                    .collect(),
            )
        };
        AnthropicBody {
            model: req.model.clone(),
            max_tokens: 1024,
            messages,
            system,
            tools,
            stream: true,
        }
    }
}

/// One decoded Anthropic SSE event.
#[derive(Debug, Clone, Deserialize)]
pub struct AnthropicEvent {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub index: Option<u32>,
    #[serde(default)]
    pub delta: Option<AnthropicDelta>,
    #[serde(default)]
    pub content_block: Option<AnthropicContentBlock>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AnthropicDelta {
    #[serde(rename = "type", default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub partial_json: Option<String>,
    #[serde(default)]
    pub stop_reason: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AnthropicContentBlock {
    #[serde(rename = "type", default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
}

#[derive(Debug, Default, Clone)]
pub struct AnthropicAccumulatedToolUse {
    pub id: String,
    pub name: String,
    pub input_json: String,
}

#[derive(Debug, Default)]
pub struct AnthropicAccumulator {
    pub text: String,
    pub tool_calls: Vec<AnthropicAccumulatedToolUse>,
    pub stop_reason: Option<String>,
}

impl AnthropicAccumulator {
    pub fn new() -> Self {
        Self::default()
    }

    /// Apply a single Anthropic event. Returns the final `LlmResponse` when
    /// the stream emits `message_stop`.
    pub fn apply(&mut self, ev: AnthropicEvent) -> Option<LlmResponse> {
        match ev.kind.as_str() {
            "content_block_start" => {
                if let Some(cb) = ev.content_block {
                    if cb.kind.as_deref() == Some("tool_use") {
                        let idx = ev.index.unwrap_or(0) as usize;
                        if idx >= self.tool_calls.len() {
                            self.tool_calls
                                .resize(idx + 1, AnthropicAccumulatedToolUse::default());
                        }
                        let slot = &mut self.tool_calls[idx];
                        slot.id = cb.id.unwrap_or_default();
                        slot.name = cb.name.unwrap_or_default();
                    }
                }
                None
            }
            "content_block_delta" => {
                if let Some(d) = ev.delta {
                    if let Some(t) = d.text {
                        self.text.push_str(&t);
                    }
                    if let Some(j) = d.partial_json {
                        let idx = ev.index.unwrap_or(0) as usize;
                        if idx < self.tool_calls.len() {
                            self.tool_calls[idx].input_json.push_str(&j);
                        }
                    }
                }
                None
            }
            "message_delta" => {
                if let Some(d) = ev.delta {
                    if let Some(sr) = d.stop_reason {
                        self.stop_reason = Some(sr);
                    }
                }
                None
            }
            "message_stop" => Some(self.finish()),
            _ => None,
        }
    }

    /// Materialize the accumulated state into an `LlmResponse`.
    pub fn finish(&self) -> LlmResponse {
        let tool_calls = self
            .tool_calls
            .iter()
            .filter(|t| !t.name.is_empty())
            .map(|t| ToolCall {
                name: t.name.clone(),
                args: serde_json::from_str(&t.input_json)
                    .unwrap_or(serde_json::Value::String(t.input_json.clone())),
                id: if t.id.is_empty() {
                    None
                } else {
                    Some(t.id.clone())
                },
            })
            .collect();
        LlmResponse {
            content: self.text.clone(),
            tool_calls,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::kernel::agent_core::backend::Message;
    use serde_json::json;

    #[test]
    fn body_basic() {
        let r = LlmRequest {
            model: "claude-3-5-sonnet".into(),
            messages: vec![
                Message {
                    role: "system".into(),
                    content: "be helpful".into(),
                    tool_call_id: None,
                    name: None,
                },
                Message {
                    role: "user".into(),
                    content: "hi".into(),
                    tool_call_id: None,
                    name: None,
                },
            ],
            tools: vec![],
        };
        let b = AnthropicBody::from_request(&r, &[]);
        let v = serde_json::to_value(&b).unwrap();
        assert_eq!(v["model"], "claude-3-5-sonnet");
        assert_eq!(v["max_tokens"], 1024);
        assert_eq!(v["system"], "be helpful");
        assert_eq!(v["messages"][0]["role"], "user");
        assert_eq!(v["stream"], true);
    }

    #[test]
    fn body_with_tool() {
        let r = LlmRequest {
            model: "claude".into(),
            messages: vec![Message {
                role: "user".into(),
                content: "call echo".into(),
                tool_call_id: None,
                name: None,
            }],
            tools: vec![json!({
                "name": "echo",
                "description": "echo",
                "parameters": { "type": "object" }
            })],
        };
        let b = AnthropicBody::from_request(&r, &r.tools);
        let v = serde_json::to_value(&b).unwrap();
        assert_eq!(v["tools"][0]["name"], "echo");
        assert_eq!(v["tools"][0]["input_schema"]["type"], "object");
    }

    #[test]
    fn body_omits_tools_when_empty() {
        let r = LlmRequest {
            model: "claude".into(),
            messages: vec![Message {
                role: "user".into(),
                content: "hi".into(),
                tool_call_id: None,
                name: None,
            }],
            tools: vec![],
        };
        let b = AnthropicBody::from_request(&r, &[]);
        let v = serde_json::to_value(&b).unwrap();
        assert!(v.get("tools").is_none());
    }

    #[test]
    fn body_tool_message_inlines_tool_result() {
        let r = LlmRequest {
            model: "claude".into(),
            messages: vec![Message {
                role: "tool".into(),
                content: "echo:hi".into(),
                tool_call_id: Some("call_1".into()),
                name: None,
            }],
            tools: vec![],
        };
        let b = AnthropicBody::from_request(&r, &[]);
        let v = serde_json::to_value(&b).unwrap();
        // Tool messages get folded into user messages with a [tool_result id=...] prefix
        assert_eq!(v["messages"][0]["role"], "user");
        let s = v["messages"][0]["content"].as_str().unwrap();
        assert!(s.contains("call_1"));
        assert!(s.contains("echo:hi"));
    }

    #[test]
    fn accumulator_text_and_tool() {
        let mut acc = AnthropicAccumulator::new();
        // message_start
        assert!(acc
            .apply(serde_json::from_value(json!({"type": "message_start"})).unwrap())
            .is_none());
        // content_block_start: text
        assert!(acc
            .apply(
                serde_json::from_value(json!({
                    "type": "content_block_start",
                    "index": 0,
                    "content_block": {"type": "text"}
                }))
                .unwrap()
            )
            .is_none());
        // text deltas
        for s in ["Hel", "lo!"] {
            assert!(acc
                .apply(
                    serde_json::from_value(json!({
                        "type": "content_block_delta",
                        "index": 0,
                        "delta": {"type": "text_delta", "text": s}
                    }))
                    .unwrap()
                )
                .is_none());
        }
        // content_block_start: tool_use
        assert!(acc
            .apply(
                serde_json::from_value(json!({
                    "type": "content_block_start",
                    "index": 1,
                    "content_block": {"type": "tool_use", "id": "tu_1", "name": "echo"}
                }))
                .unwrap()
            )
            .is_none());
        // input_json deltas
        for s in [r#"{"m"#, r#"essage":"hi"}"#] {
            assert!(acc
                .apply(
                    serde_json::from_value(json!({
                        "type": "content_block_delta",
                        "index": 1,
                        "delta": {"type": "input_json_delta", "partial_json": s}
                    }))
                    .unwrap()
                )
                .is_none());
        }
        // message_delta with stop_reason
        assert!(acc
            .apply(
                serde_json::from_value(json!({
                    "type": "message_delta",
                    "delta": {"stop_reason": "tool_use"}
                }))
                .unwrap()
            )
            .is_none());
        // message_stop
        let resp = acc
            .apply(serde_json::from_value(json!({"type": "message_stop"})).unwrap())
            .expect("finish");
        assert_eq!(resp.content, "Hello!");
        assert_eq!(resp.tool_calls.len(), 1);
        assert_eq!(resp.tool_calls[0].name, "echo");
        assert_eq!(resp.tool_calls[0].id.as_deref(), Some("tu_1"));
        assert_eq!(resp.tool_calls[0].args["message"], "hi");
    }

    #[test]
    fn accumulator_unknown_event_is_noop() {
        let mut acc = AnthropicAccumulator::new();
        assert!(acc
            .apply(serde_json::from_value(json!({"type": "ping"})).unwrap())
            .is_none());
        assert_eq!(acc.text, "");
    }
}
