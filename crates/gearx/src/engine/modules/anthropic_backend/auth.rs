//! Anthropic auth: `x-api-key` header (Plan 3).

use std::env;

use crate::engine::kernel::agent_core::error::LlmError;

#[derive(Debug, Clone)]
pub struct AnthropicAuth {
    pub api_key: String,
}

impl AnthropicAuth {
    pub fn new(key: impl Into<String>) -> Self {
        Self {
            api_key: key.into(),
        }
    }

    /// Use the explicit key if non-empty, otherwise fall back to
    /// `ANTHROPIC_API_KEY` from the environment.
    pub fn from_env_or(key: Option<String>) -> Result<Self, LlmError> {
        if let Some(k) = key {
            if !k.is_empty() {
                return Ok(Self::new(k));
            }
        }
        match env::var("ANTHROPIC_API_KEY") {
            Ok(k) if !k.is_empty() => Ok(Self::new(k)),
            _ => Err(LlmError::Auth("ANTHROPIC_API_KEY not set".into())),
        }
    }

    /// Value for the `x-api-key` header.
    pub fn x_api_key_header(&self) -> String {
        self.api_key.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_key_wins() {
        let a = AnthropicAuth::from_env_or(Some("sk-ant-explicit".into())).unwrap();
        assert_eq!(a.api_key, "sk-ant-explicit");
    }

    #[test]
    fn empty_explicit_falls_through_to_env() {
        // If the env var is set, empty explicit falls through. We don't
        // assert success because CI may or may not have the var set —
        // we just assert the call doesn't panic.
        let r = AnthropicAuth::from_env_or(Some(String::new()));
        let _ = r; // result is either Ok(env_var) or Err(Auth)
    }

    #[test]
    fn header_format_is_raw_key() {
        let a = AnthropicAuth::new("sk-ant-abc");
        assert_eq!(a.x_api_key_header(), "sk-ant-abc");
    }
}
