//! OpenAI Chat Completions protocol — request body + types.

use serde::{Deserialize, Serialize};

use crate::engine::kernel::agent_core::backend::{LlmRequest, Message};

/// The shape of the request body POSTed to `/v1/chat/completions`.
#[derive(Debug, Clone, Serialize)]
pub struct OpenAIChatBody {
    pub model: String,
    pub messages: Vec<OpenAIChatMessage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tools: Option<Vec<OpenAIChatTool>>,
    pub stream: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "role", rename_all = "lowercase")]
pub enum OpenAIChatMessage {
    System {
        content: String,
    },
    User {
        content: String,
    },
    Assistant {
        content: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        tool_calls: Option<Vec<OpenAIChatAssistantToolCall>>,
    },
    Tool {
        tool_call_id: String,
        content: String,
    },
}

/// Reference form of an assistant tool call, used when re-sending history.
#[derive(Debug, Clone, Serialize)]
pub struct OpenAIChatAssistantToolCall {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: &'static str,
    pub function: OpenAIChatFunction,
}

#[derive(Debug, Clone, Serialize)]
pub struct OpenAIChatFunction {
    pub name: String,
    pub arguments: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct OpenAIChatTool {
    #[serde(rename = "type")]
    pub kind: &'static str,
    pub function: OpenAIChatToolFunction,
}

#[derive(Debug, Clone, Serialize)]
pub struct OpenAIChatToolFunction {
    pub name: String,
    pub description: String,
    pub parameters: serde_json::Value,
}

impl OpenAIChatBody {
    /// Build an OpenAI Chat body from the kernel-level `LlmRequest`.
    pub fn from_request(req: &LlmRequest, tools_json: &[serde_json::Value]) -> Self {
        let messages = req.messages.iter().map(message_to_openai).collect();
        let tools = if tools_json.is_empty() {
            None
        } else {
            Some(
                tools_json
                    .iter()
                    .map(|t| OpenAIChatTool {
                        kind: "function",
                        function: OpenAIChatToolFunction {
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
                            parameters: t
                                .get("parameters")
                                .cloned()
                                .unwrap_or(serde_json::json!({})),
                        },
                    })
                    .collect(),
            )
        };
        OpenAIChatBody {
            model: req.model.clone(),
            messages,
            tools,
            stream: true,
            temperature: None,
            max_tokens: None,
        }
    }
}

fn message_to_openai(m: &Message) -> OpenAIChatMessage {
    match m.role.as_str() {
        "system" => OpenAIChatMessage::System {
            content: m.content.clone(),
        },
        "user" => OpenAIChatMessage::User {
            content: m.content.clone(),
        },
        "assistant" => {
            // Plan 3: round-trip the `name` (tool name) for assistant tool_calls.
            // We don't reconstruct the full tool_calls array from history here;
            // that's deferred — the `id`/`name` round-trip happens at the Tool
            // message level (see below).
            let _ = m.name.as_ref();
            OpenAIChatMessage::Assistant {
                content: Some(m.content.clone()),
                tool_calls: None,
            }
        }
        "tool" => OpenAIChatMessage::Tool {
            // Plan 3: thread the actual tool_call_id through so multi-turn
            // tool loops round-trip cleanly across LLM providers.
            tool_call_id: m.tool_call_id.clone().unwrap_or_default(),
            content: m.content.clone(),
        },
        other => {
            // Best-effort fallback for unknown roles: treat as user.
            let _ = other;
            OpenAIChatMessage::User {
                content: m.content.clone(),
            }
        }
    }
}

// ---------- SSE chunk types + accumulator (Task 2.5) ----------

use crate::engine::kernel::agent_core::backend::{LlmResponse, ToolCall};

/// One decoded chunk of the OpenAI SSE stream.
#[derive(Debug, Clone, Deserialize)]
pub struct OpenAIChatChunk {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub model: String,
    pub choices: Vec<OpenAIChatChunkChoice>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct OpenAIChatChunkChoice {
    pub index: u32,
    pub delta: OpenAIChatChunkDelta,
    #[serde(default)]
    pub finish_reason: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct OpenAIChatChunkDelta {
    #[serde(default)]
    pub role: Option<String>,
    #[serde(default)]
    pub content: Option<String>,
    #[serde(default)]
    pub tool_calls: Option<Vec<OpenAIChatChunkToolCall>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct OpenAIChatChunkToolCall {
    #[serde(default)]
    pub index: u32,
    #[serde(default)]
    pub id: Option<String>,
    #[serde(rename = "type", default)]
    pub kind: Option<String>,
    pub function: OpenAIChatChunkFunction,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct OpenAIChatChunkFunction {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub arguments: Option<String>,
}

/// Stateful accumulator that turns a sequence of `OpenAIChatChunk`s into one
/// final `LlmResponse`. Mirrors the parser-state pattern in OpenNoval's
/// `protocols/openai-chat.ts`.
#[derive(Debug, Default)]
pub struct OpenAIChatAccumulator {
    pub content: String,
    pub tool_calls: Vec<OpenAIChatAccumulatedToolCall>,
    pub finish_reason: Option<String>,
}

#[derive(Debug, Default, Clone)]
pub struct OpenAIChatAccumulatedToolCall {
    pub index: u32,
    pub id: String,
    pub name: String,
    pub arguments: String,
}

impl OpenAIChatAccumulator {
    pub fn new() -> Self {
        Self::default()
    }

    /// Apply a single chunk. Returns the final `LlmResponse` if this chunk
    /// carried a `finish_reason` (and therefore the stream is done).
    pub fn apply(&mut self, chunk: OpenAIChatChunk) -> Option<LlmResponse> {
        for c in chunk.choices {
            if let Some(text) = c.delta.content {
                self.content.push_str(&text);
            }
            if let Some(tcs) = c.delta.tool_calls {
                for tc in tcs {
                    let idx = tc.index as usize;
                    if idx >= self.tool_calls.len() {
                        self.tool_calls
                            .resize(idx + 1, OpenAIChatAccumulatedToolCall::default());
                    }
                    let slot = &mut self.tool_calls[idx];
                    if let Some(id) = tc.id {
                        slot.id = id;
                    }
                    if let Some(name) = tc.function.name {
                        slot.name = name;
                    }
                    if let Some(args) = tc.function.arguments {
                        slot.arguments.push_str(&args);
                    }
                }
            }
            if c.finish_reason.is_some() {
                self.finish_reason = c.finish_reason;
            }
        }
        if self.finish_reason.is_some() {
            Some(self.finish())
        } else {
            None
        }
    }

    pub fn finish(&self) -> LlmResponse {
        let tool_calls = self
            .tool_calls
            .iter()
            .filter(|t| !t.name.is_empty())
            .map(|t| ToolCall {
                name: t.name.clone(),
                args: serde_json::from_str(&t.arguments)
                    .unwrap_or(serde_json::Value::String(t.arguments.clone())),
                id: if t.id.is_empty() {
                    None
                } else {
                    Some(t.id.clone())
                },
            })
            .collect();
        LlmResponse {
            content: self.content.clone(),
            tool_calls,
        }
    }
}

#[cfg(test)]
mod stream_tests {
    use super::*;
    use serde_json::json;

    fn chunk(json: serde_json::Value) -> OpenAIChatChunk {
        serde_json::from_value(json).expect("chunk parses")
    }

    #[test]
    fn single_text_chunk_finishes() {
        let mut acc = OpenAIChatAccumulator::new();
        let c = chunk(json!({
            "id": "cmpl-1",
            "model": "gpt",
            "choices": [{
                "index": 0,
                "delta": { "content": "hi" },
                "finish_reason": "stop"
            }]
        }));
        let res = acc.apply(c).expect("finish");
        assert_eq!(res.content, "hi");
        assert!(res.tool_calls.is_empty());
    }

    #[test]
    fn streamed_text_concatenates() {
        let mut acc = OpenAIChatAccumulator::new();
        for piece in ["Hel", "lo", " world"] {
            let c = chunk(json!({
                "choices": [{ "index": 0, "delta": { "content": piece } }]
            }));
            assert!(acc.apply(c).is_none());
        }
        let c = chunk(json!({
            "choices": [{ "index": 0, "delta": {}, "finish_reason": "stop" }]
        }));
        let res = acc.apply(c).unwrap();
        assert_eq!(res.content, "Hello world");
    }

    #[test]
    fn streamed_tool_call_accumulates_arguments() {
        let mut acc = OpenAIChatAccumulator::new();
        let c1 = chunk(json!({
            "choices": [{
                "index": 0,
                "delta": {
                    "tool_calls": [{
                        "index": 0,
                        "id": "call_1",
                        "type": "function",
                        "function": { "name": "echo", "arguments": "" }
                    }]
                }
            }]
        }));
        assert!(acc.apply(c1).is_none());
        for frag in [r#"{"m"#, r#"essag"#, r#"e":"hi"}"#] {
            let c = chunk(json!({
                "choices": [{
                    "index": 0,
                    "delta": {
                        "tool_calls": [{
                            "index": 0,
                            "function": { "arguments": frag }
                        }]
                    }
                }]
            }));
            assert!(acc.apply(c).is_none());
        }
        let c = chunk(json!({
            "choices": [{ "index": 0, "delta": {}, "finish_reason": "tool_calls" }]
        }));
        let res = acc.apply(c).unwrap();
        assert_eq!(res.tool_calls.len(), 1);
        assert_eq!(res.tool_calls[0].name, "echo");
        assert_eq!(res.tool_calls[0].args, json!({"message": "hi"}));
    }

    #[test]
    fn no_finish_yet_returns_none() {
        let mut acc = OpenAIChatAccumulator::new();
        let c = chunk(json!({
            "choices": [{ "index": 0, "delta": { "content": "abc" } }]
        }));
        assert!(acc.apply(c).is_none());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn req_with(role: &str, content: &str) -> LlmRequest {
        LlmRequest {
            model: "gpt-test".into(),
            messages: vec![Message {
                role: role.into(),
                content: content.into(),
                tool_call_id: None,
                name: None,
            }],
            tools: vec![],
        }
    }

    #[test]
    fn user_message_serializes() {
        let r = req_with("user", "hi");
        let body = OpenAIChatBody::from_request(&r, &[]);
        let v = serde_json::to_value(&body).unwrap();
        assert_eq!(v["messages"][0]["role"], "user");
        assert_eq!(v["messages"][0]["content"], "hi");
        assert_eq!(v["stream"], true);
    }

    #[test]
    fn system_message_serializes() {
        let r = req_with("system", "you are helpful");
        let body = OpenAIChatBody::from_request(&r, &[]);
        let v = serde_json::to_value(&body).unwrap();
        assert_eq!(v["messages"][0]["role"], "system");
    }

    #[test]
    fn tool_message_has_tool_call_id_key() {
        let r = req_with("tool", "echo:hi");
        let body = OpenAIChatBody::from_request(&r, &[]);
        let v = serde_json::to_value(&body).unwrap();
        assert_eq!(v["messages"][0]["role"], "tool");
        assert!(v["messages"][0].get("tool_call_id").is_some());
    }

    #[test]
    fn tools_serialized_only_when_present() {
        let r = req_with("user", "hi");
        let body = OpenAIChatBody::from_request(&r, &[]);
        let v = serde_json::to_value(&body).unwrap();
        assert!(
            v.get("tools").is_none(),
            "tools should be omitted when empty"
        );

        let tools = vec![json!({
            "name": "echo",
            "description": "Echoes back",
            "parameters": {"type": "object"}
        })];
        let body = OpenAIChatBody::from_request(&r, &tools);
        let v = serde_json::to_value(&body).unwrap();
        assert_eq!(v["tools"][0]["type"], "function");
        assert_eq!(v["tools"][0]["function"]["name"], "echo");
    }

    #[test]
    fn tool_message_round_trips_tool_call_id() {
        let r = LlmRequest {
            model: "gpt-test".into(),
            messages: vec![Message {
                role: "tool".into(),
                content: "echo:hi".into(),
                tool_call_id: Some("call_abc".into()),
                name: None,
            }],
            tools: vec![],
        };
        let body = OpenAIChatBody::from_request(&r, &[]);
        let v = serde_json::to_value(&body).unwrap();
        assert_eq!(v["messages"][0]["role"], "tool");
        assert_eq!(v["messages"][0]["tool_call_id"], "call_abc");
        assert_eq!(v["messages"][0]["content"], "echo:hi");
    }

    #[test]
    fn tool_message_without_id_serializes_empty_string() {
        // Backward compat: if the upstream Agent forgot to record the id,
        // we still emit the key (OpenAI requires it) — empty string is
        // rejected by the API but at least the JSON shape is correct for
        // local debugging.
        let r = LlmRequest {
            model: "gpt-test".into(),
            messages: vec![Message {
                role: "tool".into(),
                content: "echo:hi".into(),
                tool_call_id: None,
                name: None,
            }],
            tools: vec![],
        };
        let body = OpenAIChatBody::from_request(&r, &[]);
        let v = serde_json::to_value(&body).unwrap();
        assert_eq!(v["messages"][0]["role"], "tool");
        assert_eq!(v["messages"][0]["tool_call_id"], "");
    }

    #[test]
    fn unknown_role_falls_back_to_user() {
        let r = req_with("thing", "hi");
        let body = OpenAIChatBody::from_request(&r, &[]);
        let v = serde_json::to_value(&body).unwrap();
        assert_eq!(v["messages"][0]["role"], "user");
    }
}
