//! Anthropic API endpoint configuration (Plan 3).

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnthropicEndpoint {
    pub base_url: String,
    pub path: String,
    pub version: String,
}

impl AnthropicEndpoint {
    pub const DEFAULT_BASE_URL: &'static str = "https://api.anthropic.com";
    pub const DEFAULT_PATH: &'static str = "/v1/messages";
    pub const DEFAULT_VERSION: &'static str = "2023-06-01";

    pub fn new(
        base_url: impl Into<String>,
        path: impl Into<String>,
        version: impl Into<String>,
    ) -> Self {
        Self {
            base_url: base_url.into(),
            path: path.into(),
            version: version.into(),
        }
    }

    /// Default Anthropic endpoint (`https://api.anthropic.com/v1/messages`,
    /// API version `2023-06-01`).
    pub fn anthropic_default() -> Self {
        Self::new(
            Self::DEFAULT_BASE_URL,
            Self::DEFAULT_PATH,
            Self::DEFAULT_VERSION,
        )
    }

    /// Build the full URL by joining base + path.
    pub fn url(&self) -> String {
        let base = self.base_url.trim_end_matches('/');
        let path = self.path.trim_start_matches('/');
        format!("{}/{}", base, path)
    }

    /// The `anthropic-version` header value.
    pub fn version_header(&self) -> String {
        self.version.clone()
    }
}

impl Default for AnthropicEndpoint {
    fn default() -> Self {
        Self::anthropic_default()
    }
}

impl fmt::Display for AnthropicEndpoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.url())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_url_and_version() {
        let e = AnthropicEndpoint::anthropic_default();
        assert_eq!(e.url(), "https://api.anthropic.com/v1/messages");
        assert_eq!(e.version_header(), "2023-06-01");
    }

    #[test]
    fn custom_url() {
        let e = AnthropicEndpoint::new(
            "https://proxy.example.com/",
            "/anthropic/v1/messages",
            "2023-06-01",
        );
        // trims trailing slash on base and leading slash on path
        assert_eq!(e.url(), "https://proxy.example.com/anthropic/v1/messages");
    }

    #[test]
    fn default_is_anthropic_default() {
        let d: AnthropicEndpoint = Default::default();
        assert_eq!(d, AnthropicEndpoint::anthropic_default());
    }
}
