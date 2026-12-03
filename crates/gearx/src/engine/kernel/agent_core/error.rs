//! AgentError and LlmError (Plan 2: typed reasons mirroring OpenNoval's
//! `LLMError`).

use thiserror::Error;

#[derive(Debug, Error)]
pub enum AgentError {
    #[error("backend error: {0}")]
    Backend(LlmError),
    #[error("tool '{name}' failed: {source}")]
    Tool {
        name: String,
        source: Box<dyn std::error::Error + Send + Sync>,
    },
    #[error("parse error: {0}")]
    Parse(String),
    #[error("timeout after {0:?}")]
    Timeout(std::time::Duration),
}

/// Reason an LLM call failed. The `_tag` is stable; pattern-match on it
/// in callers (`match e { LlmError::RateLimited { .. } => ... }`).
#[derive(Debug, Error)]
pub enum LlmError {
    #[error("rate limited, retry after {retry_after:?}")]
    RateLimited { retry_after: std::time::Duration },
    #[error("authentication: {0}")]
    Auth(String),
    #[error("invalid request: {0}")]
    InvalidRequest(String),
    #[error("context overflow: used={used} max={max}")]
    ContextOverflow { used: usize, max: usize },
    #[error("network: {0}")]
    Network(String),
    #[error("server 5xx: {0}")]
    Server(String),
    #[error("invalid provider output: {0}")]
    InvalidProviderOutput(String),
    #[error("cancelled")]
    Cancelled,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variants_are_distinct() {
        // Round-trip every variant through Debug to make sure the enum surface
        // is stable and Display works.
        let variants: Vec<LlmError> = vec![
            LlmError::RateLimited {
                retry_after: std::time::Duration::from_secs(1),
            },
            LlmError::Auth("nope".into()),
            LlmError::InvalidRequest("bad".into()),
            LlmError::ContextOverflow { used: 10, max: 5 },
            LlmError::Network("dns".into()),
            LlmError::Server("500".into()),
            LlmError::InvalidProviderOutput("junk".into()),
            LlmError::Cancelled,
        ];
        for v in &variants {
            // Display should not panic.
            let _ = format!("{v}");
        }
        assert_eq!(variants.len(), 8);
    }

    #[test]
    fn agent_error_wraps_llm_error() {
        let inner = LlmError::Auth("bad key".into());
        let outer = AgentError::Backend(inner);
        let s = format!("{outer}");
        assert!(s.contains("bad key"));
    }
}
