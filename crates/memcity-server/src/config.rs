//! LLM configuration and the redacted key wrapper (Req 15.6, 15.7, 15.10, 15.12).
use std::time::Duration;

pub const DEFAULT_LLM_BASE_URL: &str = "https://api.openai.com/v1";
pub const DEFAULT_LLM_MODEL: &str = "gpt-4o-mini";
pub const LLM_TIMEOUT: Duration = Duration::from_secs(60);

/// The `LLM_API_KEY` value. `Debug` and `Display` never print it.
#[derive(Clone, PartialEq, Eq)]
pub struct LlmKey(String);

impl LlmKey {
    /// Returns `None` for an empty key.
    pub fn new(key: impl Into<String>) -> Option<Self> {
        let key = key.into();
        if key.is_empty() {
            None
        } else {
            Some(Self(key))
        }
    }

    /// Reads `LLM_API_KEY` from the process environment. Unset or empty gives `None`.
    pub fn from_env() -> Option<Self> {
        std::env::var("LLM_API_KEY").ok().and_then(Self::new)
    }

    /// The only way to reach the secret. Use it solely to build the `Authorization` header.
    pub(crate) fn expose(&self) -> &str {
        &self.0
    }

    /// Replaces every occurrence of the key in `text` with `[redacted]`.
    pub fn scrub(&self, text: &str) -> String {
        text.replace(self.0.as_str(), "[redacted]")
    }
}

impl std::fmt::Debug for LlmKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("LlmKey([redacted])")
    }
}

impl std::fmt::Display for LlmKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("[redacted]")
    }
}

#[derive(Debug, Clone)]
pub struct LlmConfig {
    key: Option<LlmKey>,
    pub base_url: String,
    pub model: String,
    pub timeout: Duration,
}

impl LlmConfig {
    /// Programmatic constructor (tests never mutate the process environment).
    /// An empty or absent key means the LLM is unavailable.
    pub fn new(key: Option<String>, base_url: impl Into<String>, model: impl Into<String>) -> Self {
        Self {
            key: key.and_then(LlmKey::new),
            base_url: base_url.into(),
            model: model.into(),
            timeout: LLM_TIMEOUT,
        }
    }

    /// No key: no HTTP client is ever built and no outbound request is made.
    pub fn disabled() -> Self {
        Self::new(None, DEFAULT_LLM_BASE_URL, DEFAULT_LLM_MODEL)
    }

    /// Reads `LLM_API_KEY`, `LLM_BASE_URL`, `LLM_MODEL` once.
    pub fn from_env() -> Self {
        let non_empty = |name: &str| std::env::var(name).ok().filter(|v| !v.trim().is_empty());
        let mut cfg = Self::new(
            None,
            non_empty("LLM_BASE_URL").unwrap_or_else(|| DEFAULT_LLM_BASE_URL.to_string()),
            non_empty("LLM_MODEL").unwrap_or_else(|| DEFAULT_LLM_MODEL.to_string()),
        );
        cfg.key = LlmKey::from_env();
        cfg
    }

    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    pub fn llm_available(&self) -> bool {
        self.key.is_some()
    }

    pub(crate) fn key(&self) -> Option<&LlmKey> {
        self.key.as_ref()
    }

    /// `<base>/chat/completions` with any trailing slash on the base removed.
    pub fn chat_completions_url(&self) -> String {
        format!("{}/chat/completions", self.base_url.trim_end_matches('/'))
    }
}
