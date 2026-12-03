//! LLM configuration and the redacted key wrapper (Req 15.6, 15.7, 15.10, 15.12).
use std::time::Duration;

pub const DEFAULT_LLM_BASE_URL: &str = "https://openrouter.ai/api/v1";
pub const DEFAULT_LLM_MODEL: &str = "baidu/ernie-5.5-flash-preview:free";
pub const LLM_TIMEOUT: Duration = Duration::from_secs(60);

/// Set this (to anything non-empty) at run time to ignore the settings baked in at build time.
pub const NO_EMBEDDED_ENV: &str = "MEMCITY_NO_EMBEDDED_LLM";

/// LLM settings captured from the build environment (`LLM_API_KEY`, `LLM_BASE_URL`, `LLM_MODEL`).
/// Empty strings mean "was not set when the binary was built".
#[derive(Clone, Copy)]
pub struct Embedded {
    pub api_key: &'static str,
    pub base_url: &'static str,
    pub model: &'static str,
}

impl std::fmt::Debug for Embedded {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Embedded")
            .field("api_key", &if self.api_key.is_empty() { "unset" } else { "[redacted]" })
            .field("base_url", &self.base_url)
            .field("model", &self.model)
            .finish()
    }
}

/// What this binary was built with. See `build.rs`.
pub const EMBEDDED: Embedded = Embedded {
    api_key: env!("MEMCITY_EMBEDDED_LLM_API_KEY"),
    base_url: env!("MEMCITY_EMBEDDED_LLM_BASE_URL"),
    model: env!("MEMCITY_EMBEDDED_LLM_MODEL"),
};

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

    /// Reads `LLM_API_KEY`, `LLM_BASE_URL`, `LLM_MODEL` once. A value set in the process
    /// environment wins; otherwise the value baked in at build time is used (unless
    /// `MEMCITY_NO_EMBEDDED_LLM` is set), otherwise the default.
    pub fn from_env() -> Self {
        Self::from_lookup(&EMBEDDED, |name| std::env::var(name).ok())
    }

    /// `from_env` with injectable inputs (tests never mutate the process environment).
    pub fn from_lookup(embedded: &Embedded, get: impl Fn(&str) -> Option<String>) -> Self {
        let non_empty = |name: &str| get(name).filter(|v| !v.trim().is_empty());
        let use_embedded = non_empty(NO_EMBEDDED_ENV).is_none();
        let pick = |name: &str, baked: &str, default: &str| -> String {
            non_empty(name)
                .or_else(|| (use_embedded && !baked.is_empty()).then(|| baked.to_string()))
                .unwrap_or_else(|| default.to_string())
        };
        let key = non_empty("LLM_API_KEY").or_else(|| (use_embedded && !embedded.api_key.is_empty()).then(|| embedded.api_key.to_string()));
        Self::new(
            key,
            pick("LLM_BASE_URL", embedded.base_url, DEFAULT_LLM_BASE_URL),
            pick("LLM_MODEL", embedded.model, DEFAULT_LLM_MODEL),
        )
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    const BAKED: Embedded = Embedded { api_key: "baked-key", base_url: "http://baked/v1", model: "baked-model" };
    const NONE: Embedded = Embedded { api_key: "", base_url: "", model: "" };

    fn cfg(embedded: &Embedded, env: &[(&str, &str)]) -> LlmConfig {
        let map: HashMap<String, String> = env.iter().map(|(k, v)| ((*k).to_string(), (*v).to_string())).collect();
        LlmConfig::from_lookup(embedded, |n| map.get(n).cloned())
    }

    #[test]
    fn nothing_set_means_unavailable_with_defaults() {
        let c = cfg(&NONE, &[]);
        assert!(!c.llm_available());
        assert_eq!((c.base_url.as_str(), c.model.as_str()), (DEFAULT_LLM_BASE_URL, DEFAULT_LLM_MODEL));
    }

    #[test]
    fn embedded_values_are_used_when_the_environment_is_empty() {
        let c = cfg(&BAKED, &[]);
        assert!(c.llm_available());
        assert_eq!((c.base_url.as_str(), c.model.as_str()), ("http://baked/v1", "baked-model"));
        assert_eq!(c.key().map(|k| k.expose()), Some("baked-key"));
    }

    #[test]
    fn the_runtime_environment_wins_over_embedded_values() {
        let c = cfg(&BAKED, &[("LLM_API_KEY", "runtime"), ("LLM_MODEL", "m2"), ("LLM_BASE_URL", "  ")]);
        assert_eq!(c.key().map(|k| k.expose()), Some("runtime"));
        assert_eq!(c.model, "m2");
        assert_eq!(c.base_url, "http://baked/v1", "a blank value does not override");
    }

    #[test]
    fn the_opt_out_ignores_embedded_values() {
        let c = cfg(&BAKED, &[(NO_EMBEDDED_ENV, "1")]);
        assert!(!c.llm_available());
        assert_eq!((c.base_url.as_str(), c.model.as_str()), (DEFAULT_LLM_BASE_URL, DEFAULT_LLM_MODEL));
        let c = cfg(&BAKED, &[(NO_EMBEDDED_ENV, "1"), ("LLM_API_KEY", "runtime")]);
        assert_eq!(c.key().map(|k| k.expose()), Some("runtime"));
    }

    #[test]
    fn debug_output_never_shows_the_embedded_key() {
        let shown = format!("{BAKED:?} {:?}", cfg(&BAKED, &[]));
        assert!(!shown.contains("baked-key"), "{shown}");
    }
}