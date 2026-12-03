//! Bearer-token authentication for OpenAI-compatible backends.
//!
//! Resolution order (mirrors OpenNoval's `AuthOptions.bearer`):
//!   1. explicit `key` argument
//!   2. `OPENAI_API_KEY` env var
//!
//! Returns an `Auth` value that can stamp `Authorization: Bearer …` onto
//! outgoing requests. The key is held in a `String` for simplicity; if
//! memory-zeroization becomes a concern, swap for `secrecy::Secret<String>`.

use std::env;

use crate::engine::kernel::agent_core::error::LlmError;

#[derive(Debug, Clone)]
pub struct OpenAIAuth {
    pub key: String,
}

impl OpenAIAuth {
    pub fn new(key: impl Into<String>) -> Self {
        Self { key: key.into() }
    }

    /// Build auth from an explicit key, falling back to `OPENAI_API_KEY`.
    pub fn from_env_or(key: Option<String>) -> Result<Self, LlmError> {
        if let Some(k) = key {
            if !k.is_empty() {
                return Ok(Self::new(k));
            }
        }
        match env::var("OPENAI_API_KEY") {
            Ok(k) if !k.is_empty() => Ok(Self::new(k)),
            _ => Err(LlmError::Auth(
                "OpenAI API key not provided (pass api_key or set OPENAI_API_KEY)".into(),
            )),
        }
    }

    pub fn header_value(&self) -> String {
        format!("Bearer {}", self.key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_key_wins() {
        let a = OpenAIAuth::from_env_or(Some("explicit".into())).unwrap();
        assert_eq!(a.key, "explicit");
    }

    #[test]
    fn empty_explicit_falls_back_to_env() {
        // SAFETY: tests in this module run on a single test thread.
        unsafe {
            env::set_var("OPENAI_API_KEY", "from-env");
        }
        let a = OpenAIAuth::from_env_or(Some(String::new())).unwrap();
        unsafe {
            env::remove_var("OPENAI_API_KEY");
        }
        assert_eq!(a.key, "from-env");
    }

    #[test]
    fn missing_key_errors() {
        unsafe {
            env::remove_var("OPENAI_API_KEY");
        }
        let r = OpenAIAuth::from_env_or(None);
        assert!(matches!(r, Err(LlmError::Auth(_))));
    }

    #[test]
    fn header_format() {
        let a = OpenAIAuth::new("sk-abc");
        assert_eq!(a.header_value(), "Bearer sk-abc");
    }
}
