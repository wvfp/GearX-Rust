//! Cassette: recorded HTTP responses for offline LLM tests.
//!
//! Plan 3: split the LLM HTTP transport into a trait so we can swap in a
//! `ReplayTransport` that reads pre-recorded JSON responses. This makes
//! real-backend tests deterministic and offline-friendly.

use std::collections::VecDeque;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::engine::kernel::agent_core::error::LlmError;

/// A recorded HTTP exchange. Loaded from disk in tests.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Cassette {
    /// The request body that was sent. Currently only used for documentation
    /// / debugging; the test asserts the cassette shape, not the bytes.
    #[serde(default)]
    pub request: serde_json::Value,
    pub response_status: u16,
    pub response_headers: serde_json::Value,
    /// The full SSE body that the real server would have returned.
    pub response_body_sse: String,
}

impl Cassette {
    /// Read a cassette from a JSON file on disk.
    pub fn from_path(p: &Path) -> anyhow::Result<Self> {
        let s = std::fs::read_to_string(p)?;
        Ok(serde_json::from_str(&s)?)
    }
}

/// Recorded response, served back to whoever calls `Transport::send`.
#[derive(Debug, Clone)]
pub struct RecordedResponse {
    pub status: u16,
    pub headers: serde_json::Value,
    pub body_sse: String,
}

/// Fully-formed request handed to a `Transport::send`. The transport is
/// responsible for actual byte transfer; the caller already knows the URL,
/// headers, and body so this trait stays provider-agnostic.
#[derive(Debug, Clone)]
pub struct TransportRequest {
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: serde_json::Value,
}

/// Transport trait — abstracts the HTTP client so we can swap in a
/// `ReplayTransport` in tests (Plan 3).
#[async_trait::async_trait]
pub trait Transport: Send + Sync {
    async fn send(&self, request: TransportRequest) -> Result<RecordedResponse, LlmError>;
}

/// `Transport` that replays a queue of pre-recorded `Cassette`s in order.
///
/// `send` returns the front cassette **without** popping it, so a single
/// transport can be reused across multiple consumers (e.g. multi-turn E2E).
/// Use `pop_front` explicitly if you need strict one-shot semantics.
pub struct ReplayTransport {
    queue: VecDeque<Cassette>,
}

impl ReplayTransport {
    /// Build a transport from an in-memory list of cassettes.
    pub fn new(cassettes: Vec<Cassette>) -> Self {
        Self {
            queue: cassettes.into(),
        }
    }

    /// Build a transport by loading cassettes from disk. Panics if any
    /// file fails to load — this is only used in tests, and a missing
    /// fixture is a programmer error.
    pub fn from_paths<I, P>(paths: I) -> Self
    where
        I: IntoIterator<Item = P>,
        P: AsRef<Path>,
    {
        let mut q = VecDeque::new();
        for p in paths {
            let c = Cassette::from_path(p.as_ref()).expect("cassette loads");
            q.push_back(c);
        }
        Self { queue: q }
    }

    /// Pop and return the front cassette, if any.
    pub fn pop_front(&mut self) -> Option<Cassette> {
        self.queue.pop_front()
    }

    /// True when no cassettes are queued.
    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }
}

#[async_trait::async_trait]
impl Transport for ReplayTransport {
    async fn send(&self, _request: TransportRequest) -> Result<RecordedResponse, LlmError> {
        let c = self
            .queue
            .front()
            .ok_or_else(|| LlmError::Network("cassette queue empty".into()))?;
        Ok(RecordedResponse {
            status: c.response_status,
            headers: c.response_headers.clone(),
            body_sse: c.response_body_sse.clone(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cassette_deserializes() {
        let c: Cassette = serde_json::from_value(serde_json::json!({
            "request": { "model": "gpt" },
            "response_status": 200,
            "response_headers": {},
            "response_body_sse": "data: hi\n\n"
        }))
        .unwrap();
        assert_eq!(c.response_status, 200);
        assert!(c.response_body_sse.contains("hi"));
    }

    #[test]
    fn cassette_round_trips_json() {
        let c = Cassette {
            request: serde_json::json!({"model": "gpt"}),
            response_status: 201,
            response_headers: serde_json::json!({"x-test": "1"}),
            response_body_sse: "data: ok\n\n".into(),
        };
        let s = serde_json::to_string(&c).unwrap();
        let back: Cassette = serde_json::from_str(&s).unwrap();
        assert_eq!(back.response_status, 201);
        assert_eq!(back.response_body_sse, "data: ok\n\n");
    }

    #[tokio::test]
    async fn replay_transport_returns_recorded_response() {
        let c = Cassette {
            request: serde_json::json!({}),
            response_status: 200,
            response_headers: serde_json::json!({}),
            response_body_sse: "data: hi\n\n".into(),
        };
        let t = ReplayTransport::new(vec![c]);
        let r = t
            .send(TransportRequest {
                url: "http://test/".into(),
                headers: vec![],
                body: serde_json::json!({}),
            })
            .await
            .unwrap();
        assert_eq!(r.status, 200);
        assert!(r.body_sse.contains("hi"));
    }

    #[tokio::test]
    async fn empty_replay_transport_errors() {
        let t = ReplayTransport::new(vec![]);
        let r = t
            .send(TransportRequest {
                url: "http://test/".into(),
                headers: vec![],
                body: serde_json::json!({}),
            })
            .await;
        assert!(matches!(r, Err(LlmError::Network(_))));
    }

    #[tokio::test]
    async fn replay_transport_serves_front_across_calls() {
        // Multi-consumer: same transport can be polled twice and still
        // returns the first cassette (we never pop on read).
        let c1 = Cassette {
            request: serde_json::json!({}),
            response_status: 200,
            response_headers: serde_json::json!({}),
            response_body_sse: "data: first\n\n".into(),
        };
        let c2 = Cassette {
            request: serde_json::json!({}),
            response_status: 200,
            response_headers: serde_json::json!({}),
            response_body_sse: "data: second\n\n".into(),
        };
        let t = ReplayTransport::new(vec![c1.clone(), c2]);
        let r1 = t
            .send(TransportRequest {
                url: "x".into(),
                headers: vec![],
                body: serde_json::json!({}),
            })
            .await
            .unwrap();
        let r2 = t
            .send(TransportRequest {
                url: "x".into(),
                headers: vec![],
                body: serde_json::json!({}),
            })
            .await
            .unwrap();
        assert!(r1.body_sse.contains("first"));
        assert!(r2.body_sse.contains("first")); // not popped
        assert!(!t.is_empty());
    }

    #[test]
    fn pop_front_advances_queue() {
        let mut t = ReplayTransport::new(vec![Cassette {
            request: serde_json::json!({}),
            response_status: 200,
            response_headers: serde_json::json!({}),
            response_body_sse: "data: x\n\n".into(),
        }]);
        assert!(!t.is_empty());
        let _ = t.pop_front();
        assert!(t.is_empty());
    }
}
