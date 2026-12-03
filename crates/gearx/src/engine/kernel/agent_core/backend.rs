//! LlmBackend trait + BackendRegistry + MockBackend.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use crate::engine::kernel::agent_core::error::LlmError;

#[async_trait]
pub trait LlmBackend: Send + Sync {
    async fn complete(&self, req: LlmRequest) -> Result<LlmResponse, LlmError>;
    fn name(&self) -> &str;
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LlmRequest {
    pub model: String,
    pub messages: Vec<Message>,
    pub tools: Vec<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Message {
    pub role: String,
    pub content: String,
    /// OpenAI `tool_call_id` for `role == "tool"`. `None` otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
    /// Tool name for `role == "assistant"` tool_calls. `None` otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LlmResponse {
    pub content: String,
    pub tool_calls: Vec<ToolCall>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolCall {
    pub name: String,
    pub args: serde_json::Value,
    /// OpenAI `tool_call.id` (and Anthropic `tool_use.id`). `None` when the
    /// caller does not need to round-trip the call back as a tool result.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
}

#[derive(Default)]
pub struct BackendRegistry {
    map: HashMap<String, Arc<dyn LlmBackend>>,
    default: Option<String>,
}

impl BackendRegistry {
    pub fn register(&mut self, name: impl Into<String>, backend: Arc<dyn LlmBackend>) {
        let n = name.into();
        if self.map.is_empty() {
            self.default = Some(n.clone());
        }
        self.map.insert(n, backend);
    }

    pub fn get(&self, name: &str) -> Option<Arc<dyn LlmBackend>> {
        self.map.get(name).cloned()
    }

    pub fn current_default(&self) -> Option<Arc<dyn LlmBackend>> {
        self.default.as_ref().and_then(|n| self.map.get(n).cloned())
    }

    pub fn set_default(&mut self, name: &str) -> Result<(), LlmError> {
        if !self.map.contains_key(name) {
            return Err(LlmError::Network(format!(
                "backend '{name}' not registered"
            )));
        }
        self.default = Some(name.to_string());
        Ok(())
    }

    pub fn unregister(&mut self, name: &str) -> bool {
        let removed = self.map.remove(name).is_some();
        if self.default.as_deref() == Some(name) {
            self.default = self.map.keys().next().cloned();
        }
        removed
    }

    /// True if this is the first registered backend, otherwise the manually set default.
    pub fn first_or_set_default(&mut self, name: &str) {
        if self.map.is_empty() {
            self.default = Some(name.to_string());
        }
    }
}

/// A scripted LlmBackend for testing. Replays pre-recorded responses.
pub struct MockBackend {
    script: parking_lot::Mutex<VecDeque<LlmResponse>>,
    pub recorded: parking_lot::Mutex<Vec<LlmRequest>>,
}

impl MockBackend {
    pub fn new(script: Vec<LlmResponse>) -> Self {
        Self {
            script: parking_lot::Mutex::new(script.into()),
            recorded: parking_lot::Mutex::new(Vec::new()),
        }
    }
}

#[async_trait]
impl LlmBackend for MockBackend {
    async fn complete(&self, req: LlmRequest) -> Result<LlmResponse, LlmError> {
        self.recorded.lock().push(req);
        self.script
            .lock()
            .pop_front()
            .ok_or_else(|| LlmError::Network("MockBackend script exhausted".into()))
    }
    fn name(&self) -> &str {
        "mock"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Echo;
    #[async_trait]
    impl LlmBackend for Echo {
        async fn complete(&self, _req: LlmRequest) -> Result<LlmResponse, LlmError> {
            Ok(LlmResponse {
                content: "echo".into(),
                tool_calls: vec![],
            })
        }
        fn name(&self) -> &str {
            "echo"
        }
    }

    #[tokio::test]
    async fn register_and_get() {
        let mut reg = <BackendRegistry as Default>::default();
        reg.register("echo", Arc::new(Echo));
        let b = reg.get("echo").unwrap();
        let r = b
            .complete(LlmRequest {
                model: "x".into(),
                messages: vec![],
                tools: vec![],
            })
            .await
            .unwrap();
        assert_eq!(r.content, "echo");
        // First registered is default
        assert_eq!(reg.current_default().unwrap().name(), "echo");
    }

    #[test]
    fn set_default_missing_fails() {
        let mut reg = <BackendRegistry as Default>::default();
        assert!(reg.set_default("nope").is_err());
    }

    #[test]
    fn unregister_clears_default() {
        let mut reg = <BackendRegistry as Default>::default();
        reg.register("a", Arc::new(Echo));
        assert!(reg.unregister("a"));
        assert!(reg.current_default().is_none());
    }

    #[tokio::test]
    async fn mock_replays_script_and_records() {
        let mock = MockBackend::new(vec![
            LlmResponse {
                content: "one".into(),
                tool_calls: vec![],
            },
            LlmResponse {
                content: "two".into(),
                tool_calls: vec![],
            },
        ]);
        let r1 = mock
            .complete(LlmRequest {
                model: "m".into(),
                messages: vec![],
                tools: vec![],
            })
            .await
            .unwrap();
        let r2 = mock
            .complete(LlmRequest {
                model: "m".into(),
                messages: vec![],
                tools: vec![],
            })
            .await
            .unwrap();
        assert_eq!(r1.content, "one");
        assert_eq!(r2.content, "two");
        assert_eq!(mock.recorded.lock().len(), 2);
    }

    #[tokio::test]
    async fn mock_exhaustion_errors() {
        let mock = MockBackend::new(vec![]);
        let r = mock
            .complete(LlmRequest {
                model: "m".into(),
                messages: vec![],
                tools: vec![],
            })
            .await;
        assert!(matches!(r, Err(LlmError::Network(_))));
    }

    #[test]
    fn message_serializes_with_optional_fields_omitted() {
        let m = Message {
            role: "user".into(),
            content: "hi".into(),
            tool_call_id: None,
            name: None,
        };
        let v = serde_json::to_value(&m).unwrap();
        assert!(v.get("tool_call_id").is_none());
        assert!(v.get("name").is_none());
        assert_eq!(v["role"], "user");
        assert_eq!(v["content"], "hi");
    }

    #[test]
    fn message_serializes_with_tool_call_id() {
        let m = Message {
            role: "tool".into(),
            content: "result".into(),
            tool_call_id: Some("call_1".into()),
            name: None,
        };
        let v = serde_json::to_value(&m).unwrap();
        assert_eq!(v["tool_call_id"], "call_1");
        assert_eq!(v["role"], "tool");
        assert_eq!(v["content"], "result");
        assert!(v.get("name").is_none());
    }

    #[test]
    fn message_deserializes_backward_compat() {
        // Older serialized messages (without tool_call_id/name) should still parse.
        let v = serde_json::json!({ "role": "user", "content": "hi" });
        let m: Message = serde_json::from_value(v).unwrap();
        assert_eq!(m.role, "user");
        assert_eq!(m.content, "hi");
        assert!(m.tool_call_id.is_none());
        assert!(m.name.is_none());
    }
}
