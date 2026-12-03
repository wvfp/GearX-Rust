//! Endpoint configuration for OpenAI-compatible backends.

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenAIEndpoint {
    pub base_url: String,
    pub path: String,
}

impl OpenAIEndpoint {
    pub const DEFAULT_BASE_URL: &'static str = "https://api.openai.com/v1";
    pub const DEFAULT_PATH: &'static str = "/chat/completions";

    pub fn new(base_url: impl Into<String>, path: impl Into<String>) -> Self {
        Self {
            base_url: base_url.into(),
            path: path.into(),
        }
    }

    pub fn openai_default() -> Self {
        Self::new(Self::DEFAULT_BASE_URL, Self::DEFAULT_PATH)
    }

    /// Render the full URL. Caller passes the path; we glue it onto the base.
    pub fn url(&self) -> String {
        let base = self.base_url.trim_end_matches('/');
        let path = self.path.trim_start_matches('/');
        format!("{}/{}", base, path)
    }

    /// Convenience for OpenAI-compatible deployments (DeepSeek, TogetherAI, …).
    pub fn openai_compatible(base_url: impl Into<String>) -> Self {
        Self::new(base_url, Self::DEFAULT_PATH)
    }
}

impl Default for OpenAIEndpoint {
    fn default() -> Self {
        Self::openai_default()
    }
}

impl fmt::Display for OpenAIEndpoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.url())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_url() {
        let e = OpenAIEndpoint::openai_default();
        assert_eq!(e.url(), "https://api.openai.com/v1/chat/completions");
    }

    #[test]
    fn strips_trailing_slash() {
        let e = OpenAIEndpoint::new("https://api.deepseek.com/v1/", "/chat/completions");
        assert_eq!(e.url(), "https://api.deepseek.com/v1/chat/completions");
    }

    #[test]
    fn openai_compatible_helper() {
        let e = OpenAIEndpoint::openai_compatible("https://api.together.xyz/v1");
        assert_eq!(e.url(), "https://api.together.xyz/v1/chat/completions");
    }
}
