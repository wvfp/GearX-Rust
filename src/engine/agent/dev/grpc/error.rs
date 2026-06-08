//! Map internal `AgentError` to `tonic::Status`.
//!
//! The gRPC server uses these mappings when `HostState::dispatch`
//! reports a failure to a streaming RPC. Each variant is mapped to
//! the closest gRPC status-code semantic so that cross-language
//! clients can react programmatically.

use tonic::Status;

use crate::engine::kernel::agent_core::{AgentError, LlmError};

/// Convert an `AgentError` into a `tonic::Status` with the most
/// semantically accurate gRPC code.
pub fn agent_to_status(err: AgentError) -> Status {
    match err {
        AgentError::Backend(le) => llm_to_status(le),
        AgentError::Parse(msg) => Status::invalid_argument(msg),
        AgentError::Tool { name, source } => {
            Status::failed_precondition(format!("tool {name}: {source}"))
        }
        AgentError::Timeout(d) => {
            Status::deadline_exceeded(format!("agent timed out after {d:?}"))
        }
    }
}

fn llm_to_status(err: LlmError) -> Status {
    match err {
        LlmError::Auth(_) => Status::unauthenticated("invalid credentials"),
        LlmError::InvalidRequest(_) => Status::invalid_argument("invalid request"),
        LlmError::RateLimited { .. } => Status::resource_exhausted("rate limited"),
        LlmError::Network(_) => Status::unavailable("network error"),
        LlmError::Server(_) => Status::internal("upstream LLM error"),
        LlmError::InvalidProviderOutput(_) => Status::internal("invalid provider output"),
        LlmError::ContextOverflow { .. } => {
            Status::invalid_argument("context overflow")
        }
        LlmError::Cancelled => Status::cancelled("LLM cancelled"),
    }
}
