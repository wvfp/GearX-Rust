//! `AnthropicBackend`: real `LlmBackend` over HTTP+SSE (Plan 3).
//!
//! Mirrors `OpenAIBackend` but uses the Anthropic `/v1/messages` wire format
//! and the `AnthropicAccumulator` for SSE → `LlmResponse` conversion.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;

use crate::engine::kernel::agent_core::backend::{LlmBackend, LlmRequest, LlmResponse};
use crate::engine::kernel::agent_core::cassette::{Transport, TransportRequest};
use crate::engine::kernel::agent_core::error::LlmError;
use crate::engine::modules::openai_backend::retry::with_retry;
use crate::engine::modules::openai_backend::transport::{RecordedResponse, ReqwestTransport};

use super::auth::AnthropicAuth;
use super::endpoint::AnthropicEndpoint;
use super::protocol::{AnthropicAccumulator, AnthropicBody, AnthropicEvent};

pub struct AnthropicBackend {
    pub endpoint: AnthropicEndpoint,
    pub auth: AnthropicAuth,
    pub transport: Arc<dyn Transport>,
}

impl AnthropicBackend {
    /// Build a backend that uses a real `reqwest::Client` (default).
    pub fn new(endpoint: AnthropicEndpoint, auth: AnthropicAuth) -> Self {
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
        endpoint: AnthropicEndpoint,
        auth: AnthropicAuth,
        transport: Arc<dyn Transport>,
    ) -> Self {
        Self {
            endpoint,
            auth,
            transport,
        }
    }

    pub fn from_env(endpoint: AnthropicEndpoint) -> Result<Self, LlmError> {
        let auth = AnthropicAuth::from_env_or(None)?;
        Ok(Self::new(endpoint, auth))
    }
}

#[async_trait]
impl LlmBackend for AnthropicBackend {
    fn name(&self) -> &str { "anthropic" }

    async fn complete(&self, req: LlmRequest) -> Result<LlmResponse, LlmError> {
        let body = AnthropicBody::from_request(&req, &req.tools);
        let t_req = TransportRequest {
            url: self.endpoint.url(),
            headers: vec![
                ("x-api-key".into(), self.auth.x_api_key_header()),
                ("anthropic-version".into(), self.endpoint.version_header()),
                ("Content-Type".into(), "application/json".into()),
            ],
            body: serde_json::to_value(&body)
                .map_err(|e| LlmError::InvalidProviderOutput(e.to_string()))?,
        };

        let response: RecordedResponse =
            with_retry(3, Duration::from_millis(500), || async {
                let r = self
                    .transport
                    .send(TransportRequest { ..t_req.clone() })
                    .await
                    .map_err(|e| LlmError::Network(e.to_string()))?;
                match r.status {
                    429 => Err(LlmError::RateLimited { retry_after: Duration::from_secs(1) }),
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

        // Walk the SSE body. Anthropic SSE uses `event: <name>\ndata: <json>`
        // pairs; we only need the `data:` lines (the `type` field inside the
        // JSON object is authoritative for the event kind).
        let mut acc = AnthropicAccumulator::new();
        let buffer = response.body_sse;
        for raw_line in buffer.lines() {
            let line = raw_line.trim();
            if line.is_empty() {
                continue;
            }
            if let Some(rest) = line.strip_prefix("data:") {
                let data = rest.trim();
                if data.is_empty() {
                    continue;
                }
                let ev: AnthropicEvent = serde_json::from_str(data).map_err(|e| {
                    LlmError::InvalidProviderOutput(format!("SSE JSON: {e}; data={data}"))
                })?;
                if let Some(r) = acc.apply(ev) {
                    return Ok(r);
                }
            }
            // Lines starting with `event:` are skipped — the `type` field
            // inside the JSON is the source of truth.
        }
        Ok(acc.finish())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::kernel::agent_core::backend::Message;
    use crate::engine::kernel::agent_core::cassette::ReplayTransport;
    use std::path::PathBuf;

    fn cassette(name: &str) -> PathBuf {
        let mut p = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        p.push("tests");
        p.push("fixtures");
        p.push("anthropic");
        p.push(name);
        p
    }

    #[tokio::test]
    async fn replays_text_cassette() {
        let transport = ReplayTransport::from_paths([cassette("text.json")]);
        let backend = AnthropicBackend::with_transport(
            AnthropicEndpoint::anthropic_default(),
            AnthropicAuth::new("sk-ant-test"),
            Arc::new(transport),
        );
        let req = LlmRequest {
            model: "claude-3-5-sonnet".into(),
            messages: vec![Message {
                role: "user".into(),
                content: "hi".into(),
                tool_call_id: None,
                name: None,
            }],
            tools: vec![],
        };
        let resp = backend.complete(req).await.expect("complete");
        assert_eq!(resp.content, "Hello from Claude");
        assert!(resp.tool_calls.is_empty());
    }

    #[test]
    fn name_is_anthropic() {
        let b = AnthropicBackend::with_transport(
            AnthropicEndpoint::anthropic_default(),
            AnthropicAuth::new("k"),
            // We don't need a real transport to read the name.
            Arc::new(ReqwestTransport::new(Duration::from_millis(10))),
        );
        assert_eq!(b.name(), "anthropic");
    }
}
