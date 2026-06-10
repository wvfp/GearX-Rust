//! HTTP transport for the OpenAI backend.
//!
//! Plan 3: extract the byte-transfer concern into a small wrapper. The
//! `OpenAIBackend` itself never touches reqwest — it just calls
//! `Transport::send` and parses the response. The real implementation
//! lives in `ReqwestTransport`; tests substitute `ReplayTransport`
//! (from `kernel::agent_core::cassette`).

use std::time::Duration;

use async_trait::async_trait;
use reqwest::Client;
use serde_json::Value;

use crate::engine::kernel::agent_core::cassette::{Transport, TransportRequest};
use crate::engine::kernel::agent_core::error::LlmError;

// Re-export so sibling modules (backend) can use one import path.
pub use crate::engine::kernel::agent_core::cassette::RecordedResponse;

/// Real `Transport` backed by a `reqwest::Client`.
///
/// `TransportRequest` carries the full URL + headers + body so this struct
/// has no provider-specific knowledge — it just posts JSON and returns
/// the full response body as a string.
pub struct ReqwestTransport {
    client: Client,
}

impl ReqwestTransport {
    pub fn new(timeout: Duration) -> Self {
        let client = Client::builder()
            .timeout(timeout)
            .build()
            .expect("reqwest client builds");
        Self { client }
    }
}

#[async_trait]
impl Transport for ReqwestTransport {
    async fn send(&self, req: TransportRequest) -> Result<RecordedResponse, LlmError> {
        let mut builder = self.client.post(&req.url);
        for (k, v) in &req.headers {
            builder = builder.header(k, v);
        }
        let res = builder
            .json(&req.body)
            .send()
            .await
            .map_err(|e| LlmError::Network(e.to_string()))?;
        let status = res.status().as_u16();
        let mut headers = serde_json::Map::new();
        for (k, v) in res.headers().iter() {
            headers.insert(
                k.as_str().to_string(),
                Value::String(v.to_str().unwrap_or("").to_string()),
            );
        }
        let body_sse = res
            .text()
            .await
            .map_err(|e| LlmError::Network(e.to_string()))?;
        Ok(RecordedResponse {
            status,
            headers: Value::Object(headers),
            body_sse,
        })
    }
}
