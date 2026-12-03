//! Tier 3: LLM explanation via an OpenAI-compatible chat completions endpoint (Req 15).
//!
//! Nothing here runs unless a key is configured and a user posts to the explain route.
use crate::config::{LlmConfig, LlmKey};
use crate::disasm::DisasmResult;
use memcity_core::hexaddr;
use memcity_core::{FunctionRecord, FunctionRole};
use serde_json::{json, Value};
use std::fmt::Write as _;

/// Maximum number of instructions included in the prompt.
pub const MAX_PROMPT_INSTRUCTIONS: usize = 2000;

/// Upstream error bodies are cut to this many characters before they reach an error message.
const MAX_UPSTREAM_BODY_CHARS: usize = 200;

/// Installs the pure-Rust rustls crypto provider once per process. Safe to call repeatedly.
pub fn install_crypto_provider() {
    if rustls::crypto::CryptoProvider::get_default().is_none() {
        // Err means another thread installed a provider first, which is fine.
        let _ = rustls::crypto::CryptoProvider::install_default(rustls_rustcrypto::provider());
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExplainError {
    Timeout,
    Transport(String),
    Status { status: u16, body: String },
    BadResponse(String),
}

impl std::fmt::Display for ExplainError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ExplainError::Timeout => write!(f, "LLM request timed out"),
            ExplainError::Transport(m) => write!(f, "LLM request failed: {m}"),
            ExplainError::Status { status, body } if body.is_empty() => {
                write!(f, "LLM endpoint returned HTTP {status}")
            }
            ExplainError::Status { status, body } => {
                write!(f, "LLM endpoint returned HTTP {status}: {body}")
            }
            ExplainError::BadResponse(m) => write!(f, "LLM response was unusable: {m}"),
        }
    }
}

impl std::error::Error for ExplainError {}

pub fn role_name(role: FunctionRole) -> &'static str {
    match role {
        FunctionRole::Entry => "entry",
        FunctionRole::Export => "export",
        FunctionRole::Ruin => "ruin",
        FunctionRole::Function => "function",
    }
}

/// Builds the user prompt: names, address, size, section, role, the first
/// `MAX_PROMPT_INSTRUCTIONS` instructions and the names of known call targets.
pub fn build_prompt(func: &FunctionRecord, section_name: &str, disasm: &DisasmResult) -> String {
    let mut p = String::new();
    let _ = writeln!(p, "Explain what this x86-64 function does in plain English.");
    let _ = writeln!(p, "Raw name: {}", func.raw_name);
    let _ = writeln!(p, "Demangled name: {}", func.demangled_name);
    let _ = writeln!(p, "Address: {}", hexaddr::to_hex(func.addr));
    let _ = writeln!(p, "Size: {} bytes ({})", func.size, hexaddr::to_hex(func.size));
    let _ = writeln!(p, "Section: {section_name}");
    let _ = writeln!(p, "Role: {}", role_name(func.role));

    let known: Vec<String> = disasm
        .call_targets
        .iter()
        .filter_map(|t| t.name.as_ref().map(|n| format!("{n} ({})", hexaddr::to_hex(t.addr))))
        .collect();
    if known.is_empty() {
        let _ = writeln!(p, "Known call targets: none");
    } else {
        let _ = writeln!(p, "Known call targets: {}", known.join(", "));
    }

    let total = disasm.instructions.len();
    let shown = total.min(MAX_PROMPT_INSTRUCTIONS);
    let _ = writeln!(p, "Disassembly (Intel syntax, first {shown} of {total} instructions):");
    for ins in disasm.instructions.iter().take(MAX_PROMPT_INSTRUCTIONS) {
        let _ = writeln!(p, "{}: {}", hexaddr::to_hex(ins.addr), ins.text);
    }
    if disasm.truncated {
        let _ = writeln!(p, "(the function is larger than the disassembly cap; the listing is truncated)");
    }
    p
}

/// Request body for `<base>/chat/completions`.
pub fn build_request_body(model: &str, prompt: &str) -> Value {
    json!({
        "model": model,
        "messages": [
            {
                "role": "system",
                "content": "You are a reverse engineering assistant. Explain disassembled functions clearly and concisely in plain English."
            },
            { "role": "user", "content": prompt }
        ],
        "reasoning" : { "enabled" : false }
    })
}

/// Extracts `choices[0].message.content`.
pub fn parse_completion(body: &Value) -> Result<String, ExplainError> {
    body.pointer("/choices/0/message/content")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .ok_or_else(|| ExplainError::BadResponse("missing choices[0].message.content".to_string()))
}

fn truncate_chars(s: &str, max: usize) -> String {
    let mut out: String = s.chars().take(max).collect();
    if s.chars().count() > max {
        out.push_str("...");
    }
    out
}

/// HTTP client for the LLM endpoint. Only exists when a key is configured.
pub struct ExplainClient {
    http: reqwest::Client,
    url: String,
    model: String,
    key: LlmKey,
}

impl std::fmt::Debug for ExplainClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ExplainClient").field("url", &self.url).field("model", &self.model).finish_non_exhaustive()
    }
}

impl ExplainClient {
    /// Builds the client. `Ok(None)` when no key is configured (no client is created in that case).
    pub fn new(cfg: &LlmConfig) -> Result<Option<Self>, String> {
        let Some(key) = cfg.key() else {
            return Ok(None);
        };
        install_crypto_provider();
        let http = reqwest::Client::builder()
            .timeout(cfg.timeout)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|e| format!("cannot build HTTP client: {e}"))?;
        Ok(Some(Self {
            http,
            url: cfg.chat_completions_url(),
            model: cfg.model.clone(),
            key: key.clone(),
        }))
    }

    /// One chat completions request. Errors never contain the key.
    pub async fn explain(&self, prompt: &str) -> Result<String, ExplainError> {
        self.explain_inner(prompt).await.map_err(|e| self.scrub_error(e))
    }

    async fn explain_inner(&self, prompt: &str) -> Result<String, ExplainError> {
        let body = build_request_body(&self.model, prompt);
        let resp = self
            .http
            .post(&self.url)
            .bearer_auth(self.key.expose())
            .json(&body)
            .send()
            .await
            .map_err(map_reqwest_error)?;
        let status = resp.status();
        if !status.is_success() {
            let text = resp.text().await.unwrap_or_default();
            return Err(ExplainError::Status {
                status: status.as_u16(),
                body: truncate_chars(text.trim(), MAX_UPSTREAM_BODY_CHARS),
            });
        }
        let value: Value = resp.json().await.map_err(|e| {
            if e.is_timeout() {
                ExplainError::Timeout
            } else {
                ExplainError::BadResponse(format!("invalid JSON: {}", error_chain(&e)))
            }
        })?;
        parse_completion(&value)
    }

    fn scrub_error(&self, e: ExplainError) -> ExplainError {
        match e {
            ExplainError::Timeout => ExplainError::Timeout,
            ExplainError::Transport(m) => ExplainError::Transport(self.key.scrub(&m)),
            ExplainError::Status { status, body } => {
                ExplainError::Status { status, body: self.key.scrub(&body) }
            }
            ExplainError::BadResponse(m) => ExplainError::BadResponse(self.key.scrub(&m)),
        }
    }
}

fn error_chain(e: &(dyn std::error::Error + 'static)) -> String {
    let mut out = e.to_string();
    let mut src = e.source();
    while let Some(s) = src {
        let _ = write!(out, ": {s}");
        src = s.source();
    }
    out
}

fn map_reqwest_error(e: reqwest::Error) -> ExplainError {
    if e.is_timeout() {
        ExplainError::Timeout
    } else {
        ExplainError::Transport(truncate_chars(&error_chain(&e), MAX_UPSTREAM_BODY_CHARS * 2))
    }
}
