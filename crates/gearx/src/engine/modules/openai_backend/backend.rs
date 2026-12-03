//! `OpenAIBackend`: real `LlmBackend` over HTTP+SSE.
//!
//! Plan 3: the actual byte transfer is delegated to a `Transport` so tests
//! can plug in `ReplayTransport` (offline) while production uses
//! `ReqwestTransport` (real HTTP).

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;

use crate::engine::kernel::agent_core::backend::{LlmBackend, LlmRequest, LlmResponse, Message};
use crate::engine::kernel::agent_core::cassette::{Transport, TransportRequest};
use crate::engine::kernel::agent_core::error::LlmError;

use super::auth::OpenAIAuth;
use super::endpoint::OpenAIEndpoint;
use super::protocol::{OpenAIChatAccumulator, OpenAIChatBody, OpenAIChatChunk};
use super::retry::with_retry;
use super::transport::{RecordedResponse, ReqwestTransport};

pub struct OpenAIBackend {
    pub endpoint: OpenAIEndpoint,
    pub auth: OpenAIAuth,
    pub transport: Arc<dyn Transport>,
}

impl OpenAIBackend {
    /// Build a backend that uses a real `reqwest::Client` (default).
    pub fn new(endpoint: OpenAIEndpoint, auth: OpenAIAuth) -> Self {
        let transport: Arc<dyn Transport> =
            Arc::new(ReqwestTransport::new(Duration::from_secs(120)));
        Self {
            endpoint,
            auth,
            transport,
        }
    }

    /// Build a backend with a custom transport (used by tests to plug in
    /// `ReplayTransport`).
    pub fn with_transport(
        endpoint: OpenAIEndpoint,
        auth: OpenAIAuth,
        transport: Arc<dyn Transport>,
    ) -> Self {
        Self {
            endpoint,
            auth,
            transport,
        }
    }

    pub fn from_env(endpoint: OpenAIEndpoint) -> Result<Self, LlmError> {
        let auth = OpenAIAuth::from_env_or(None)?;
        Ok(Self::new(endpoint, auth))
    }
}

#[async_trait]
impl LlmBackend for OpenAIBackend {
    fn name(&self) -> &str {
        "openai"
    }

    async fn complete(&self, req: LlmRequest) -> Result<LlmResponse, LlmError> {
        // LlmRequest.tools is `Vec<serde_json::Value>` — the body builder
        // turns each entry into an `OpenAIChatTool` directly.
        let body = OpenAIChatBody::from_request(&req, &req.tools);
        let url = self.endpoint.url();
        let header = self.auth.header_value();

        // Retry on 429/5xx. Each attempt builds a fresh request body.
        let t_req = TransportRequest {
            url: url.clone(),
            headers: vec![
                ("Authorization".into(), header.clone()),
                ("Content-Type".into(), "application/json".into()),
            ],
            body: serde_json::to_value(&body)
                .map_err(|e| LlmError::InvalidProviderOutput(e.to_string()))?,
        };

        let response: RecordedResponse = with_retry(3, Duration::from_millis(500), || async {
            let r = self
                .transport
                .send(TransportRequest { ..t_req.clone() })
                .await
                .map_err(|e| LlmError::Network(e.to_string()))?;
            match r.status {
                429 => Err(LlmError::RateLimited {
                    retry_after: Duration::from_secs(1),
                }),
                s if (500..600).contains(&s) => Err(LlmError::Server(format!("HTTP {s}"))),
                s if !(200..300).contains(&s) => {
                    if s == 401 || s == 403 {
                        Err(LlmError::Auth(format!("HTTP {s}: {}", r.body_sse)))
                    } else {
                        Err(LlmError::InvalidRequest(format!(
                            "HTTP {s}: {}",
                            r.body_sse
                        )))
                    }
                }
                _ => Ok(r),
            }
        })
        .await?;

        // Parse the SSE body. Both real and replay transports already
        // collect the full body into a single string before returning,
        // so we just walk it line-by-line here.
        let mut acc = OpenAIChatAccumulator::new();
        let buffer = response.body_sse;
        let mut start = 0usize;
        while let Some(end) = buffer[start..].find("\n\n").map(|o| start + o) {
            let event = &buffer[start..end];
            start = end + 2;
            for line in event.lines() {
                if let Some(rest) = line.strip_prefix("data:") {
                    let data = rest.trim();
                    if data == "[DONE]" {
                        return Ok(acc.finish());
                    }
                    if data.is_empty() {
                        continue;
                    }
                    let chunk: OpenAIChatChunk = serde_json::from_str(data).map_err(|e| {
                        LlmError::InvalidProviderOutput(format!("SSE JSON: {e}; data={data}"))
                    })?;
                    if let Some(resp) = acc.apply(chunk) {
                        return Ok(resp);
                    }
                }
            }
        }
        Ok(acc.finish())
    }
}

/// Helper: build a `LlmRequest` with one user message (used in tests).
pub fn single_user_request(model: impl Into<String>, content: impl Into<String>) -> LlmRequest {
    LlmRequest {
        model: model.into(),
        messages: vec![Message {
            role: "user".into(),
            content: content.into(),
            tool_call_id: None,
            name: None,
        }],
        tools: vec![],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn body_serializes_with_user_message() {
        let req = single_user_request("gpt-4o-mini", "hi");
        let tools = vec![
            json!({ "name": "echo", "description": "echo", "parameters": { "type": "object" } }),
        ];
        let body = OpenAIChatBody::from_request(&req, &tools);
        let s = serde_json::to_value(&body).unwrap();
        assert_eq!(s["model"], "gpt-4o-mini");
        assert_eq!(s["stream"], true);
        assert_eq!(s["messages"][0]["role"], "user");
        assert_eq!(s["messages"][0]["content"], "hi");
        assert_eq!(s["tools"][0]["type"], "function");
        assert_eq!(s["tools"][0]["function"]["name"], "echo");
    }

    #[test]
    fn openai_backend_construction() {
        let ep = OpenAIEndpoint::openai_default();
        let auth = OpenAIAuth::new("sk-test");
        let b = OpenAIBackend::new(ep, auth);
        assert_eq!(b.name(), "openai");
    }

    #[test]
    fn body_includes_tool_history() {
        // Full multi-turn round-trip: user → assistant(tool_name) → tool(result+id)
        let req = LlmRequest {
            model: "gpt".into(),
            messages: vec![
                Message {
                    role: "user".into(),
                    content: "please call echo".into(),
                    tool_call_id: None,
                    name: None,
                },
                Message {
                    role: "assistant".into(),
                    content: "calling echo".into(),
                    tool_call_id: None,
                    name: Some("echo".into()),
                },
                Message {
                    role: "tool".into(),
                    content: "echo:hi".into(),
                    tool_call_id: Some("call_1".into()),
                    name: None,
                },
            ],
            tools: vec![],
        };
        let body = OpenAIChatBody::from_request(&req, &[]);
        let v = serde_json::to_value(&body).unwrap();
        let msgs = v["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 3);
        assert_eq!(msgs[0]["role"], "user");
        assert_eq!(msgs[1]["role"], "assistant");
        assert_eq!(msgs[2]["role"], "tool");
        assert_eq!(msgs[2]["tool_call_id"], "call_1");
        assert_eq!(msgs[2]["content"], "echo:hi");
    }
}

#[cfg(test)]
mod cassette_tests {
    //! E2E: drive the real `OpenAIBackend::complete` through `ReplayTransport`
    //! + a pre-recorded cassette. Zero network, deterministic.

    use super::*;
    use crate::engine::kernel::agent_core::cassette::ReplayTransport;
    use crate::engine::kernel::agent_core::LlmBackend;
    use std::path::PathBuf;

    fn cassette_path(name: &str) -> PathBuf {
        let mut p = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        p.push("tests");
        p.push("fixtures");
        p.push("openai");
        p.push(name);
        p
    }

    fn replay_backend(name: &str) -> OpenAIBackend {
        let transport = ReplayTransport::from_paths([cassette_path(name)]);
        OpenAIBackend::with_transport(
            OpenAIEndpoint::openai_default(),
            OpenAIAuth::new("sk-test"),
            Arc::new(transport),
        )
    }

    #[tokio::test]
    async fn replays_simple_text_cassette() {
        let backend = replay_backend("simple_text.json");
        let req = LlmRequest {
            model: "gpt-4o-mini".into(),
            messages: vec![Message {
                role: "user".into(),
                content: "say hi".into(),
                tool_call_id: None,
                name: None,
            }],
            tools: vec![],
        };
        let resp = backend.complete(req).await.expect("complete");
        assert_eq!(resp.content, "Hello!");
        assert!(resp.tool_calls.is_empty());
    }

    #[tokio::test]
    async fn replays_single_tool_call_cassette() {
        let backend = replay_backend("single_tool_call.json");
        let req = LlmRequest {
            model: "gpt-4o-mini".into(),
            messages: vec![Message {
                role: "user".into(),
                content: "call echo".into(),
                tool_call_id: None,
                name: None,
            }],
            tools: vec![],
        };
        let resp = backend.complete(req).await.expect("complete");
        assert_eq!(resp.tool_calls.len(), 1);
        assert_eq!(resp.tool_calls[0].name, "echo");
        assert_eq!(resp.tool_calls[0].id.as_deref(), Some("call_x1"));
        assert_eq!(resp.tool_calls[0].args["message"], "hi from cassette");
    }

    #[tokio::test]
    async fn replays_multi_turn_tool_cassette() {
        let backend = replay_backend("multi_turn_tool.json");
        let req = LlmRequest {
            model: "gpt-4o-mini".into(),
            messages: vec![
                Message {
                    role: "user".into(),
                    content: "call echo".into(),
                    tool_call_id: None,
                    name: None,
                },
                Message {
                    role: "assistant".into(),
                    content: String::new(),
                    tool_call_id: None,
                    name: Some("echo".into()),
                },
                Message {
                    role: "tool".into(),
                    content: "echo:hi".into(),
                    tool_call_id: Some("call_x1".into()),
                    name: None,
                },
            ],
            tools: vec![],
        };
        let resp = backend.complete(req).await.expect("complete");
        assert_eq!(resp.content, "The tool said: hi");
        assert!(resp.tool_calls.is_empty());
    }
}
