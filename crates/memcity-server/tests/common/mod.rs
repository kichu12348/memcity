//! Shared helpers for integration tests. Everything here is offline and loopback-only.
#![allow(dead_code)]

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::post;
use axum::{Json, Router};
use memcity_core::layout::Layout;
use memcity_core::{
    DiscoverySource, FunctionRecord, FunctionRole, Section, SectionFlags, SectionType, Tier1Data,
};
use memcity_server::{build_router, AppState};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::net::TcpListener;

pub const F0: u64 = 0x1000;
pub const F1: u64 = 0x1020;
pub const F2: u64 = 0x1030;
pub const F3_NO_BYTES: u64 = 0x2000;
pub const UNKNOWN_CALL_TARGET: u64 = 0x1800;

pub fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures")
}

pub fn empty_layout() -> Layout {
    Layout { districts: vec![], buildings: vec![], stacks: vec![], props: vec![], roads: vec![] }
}

fn func(addr: u64, size: u64, name: &str, section_index: usize) -> FunctionRecord {
    FunctionRecord {
        addr,
        size,
        raw_name: name.to_string(),
        demangled_name: name.to_string(),
        section_index,
        role: FunctionRole::Function,
        entropy: 2.5,
        source: DiscoverySource::Symbol,
    }
}

/// A tiny hand-made "binary": 0x200 bytes of header, then 0x40 bytes of `.text` at vaddr 0x1000.
///
/// * `F0` (0x18 bytes): `sub rsp,0x28; call F1; call F1; call 0x1800; add rsp,0x28; ret`
/// * `F1` (3 bytes): `xor eax,eax; ret`
/// * `F2` (3 bytes): `06 90 c3` (0x06 is invalid in 64-bit mode)
/// * `F3_NO_BYTES`: lives in a section with no file-backed bytes
pub fn synthetic_binary() -> (Vec<u8>, Tier1Data) {
    let mut file = vec![0u8; 0x200];
    let mut text = vec![0xccu8; 0x40];
    let f0: [u8; 0x18] = [
        0x48, 0x83, 0xec, 0x28, //
        0xe8, 0x17, 0x00, 0x00, 0x00, //
        0xe8, 0x12, 0x00, 0x00, 0x00, //
        0xe8, 0xed, 0x07, 0x00, 0x00, //
        0x48, 0x83, 0xc4, 0x28, //
        0xc3,
    ];
    text[..0x18].copy_from_slice(&f0);
    text[0x20..0x23].copy_from_slice(&[0x31, 0xc0, 0xc3]);
    text[0x30..0x33].copy_from_slice(&[0x06, 0x90, 0xc3]);
    file.extend_from_slice(&text);

    let t1 = Tier1Data {
        sections: vec![
            Section {
                name: ".text".into(),
                vaddr: 0x1000,
                vsize: 0x40,
                file_offset: 0x200,
                file_size: 0x40,
                section_type: SectionType::Code,
                flags: SectionFlags { r: true, w: false, x: true },
            },
            Section {
                name: ".bss".into(),
                vaddr: 0x2000,
                vsize: 0x100,
                file_offset: 0,
                file_size: 0,
                section_type: SectionType::Data,
                flags: SectionFlags { r: true, w: true, x: false },
            },
        ],
        functions_total: 4,
        functions: vec![
            func(F0, 0x18, "entry_fn", 0),
            func(F1, 3, "helper", 0),
            func(F2, 3, "bad_bytes", 0),
            func(F3_NO_BYTES, 0x10, "bss_fn", 1),
        ],
        strings: vec![],
        strings_total: 0,
        warnings: 0,
        entry_addr: Some(F0),
    };
    (file, t1)
}

/// Writes the synthetic binary into `dir` and returns its path.
pub fn write_synthetic(dir: &Path) -> (PathBuf, Tier1Data) {
    let (bytes, t1) = synthetic_binary();
    let path = dir.join("synthetic.bin");
    std::fs::write(&path, bytes).expect("write synthetic binary");
    (path, t1)
}

pub fn state_for(path: &Path, t1: Tier1Data, llm: memcity_server::LlmConfig) -> AppState {
    AppState::with_layout(t1, &empty_layout(), path, llm).expect("state")
}

/// Starts the real router on an ephemeral loopback port.
pub async fn start(state: AppState) -> SocketAddr {
    start_router(build_router(state)).await
}

pub async fn start_router(app: Router) -> SocketAddr {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    addr
}

pub fn http() -> reqwest::Client {
    memcity_server::explain::install_crypto_provider();
    reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
        .expect("client")
}

pub async fn get_json(client: &reqwest::Client, url: &str) -> (u16, Value) {
    let resp = client.get(url).send().await.expect("request");
    let status = resp.status().as_u16();
    let text = resp.text().await.expect("body");
    (status, serde_json::from_str(&text).unwrap_or(Value::String(text)))
}

#[derive(Clone)]
pub enum MockMode {
    /// 200 with an OpenAI-style completion containing this text.
    Ok(String),
    /// Non-2xx with this body.
    Status(u16, String),
    /// Wait this long, then answer 200.
    Delay(Duration, String),
    /// 200 with a JSON body that has no `choices`.
    Malformed,
}

pub struct Recorded {
    pub authorization: Option<String>,
    pub body: Value,
}

/// A loopback OpenAI-compatible endpoint.
pub struct MockLlm {
    pub base_url: String,
    pub requests: Arc<Mutex<Vec<Recorded>>>,
    pub mode: Arc<Mutex<MockMode>>,
}

impl MockLlm {
    pub fn count(&self) -> usize {
        self.requests.lock().unwrap().len()
    }
    pub fn set_mode(&self, mode: MockMode) {
        *self.mode.lock().unwrap() = mode;
    }
}

#[derive(Clone)]
struct MockState {
    requests: Arc<Mutex<Vec<Recorded>>>,
    mode: Arc<Mutex<MockMode>>,
}

async fn mock_handler(
    State(st): State<MockState>,
    headers: axum::http::HeaderMap,
    Json(body): Json<Value>,
) -> axum::response::Response {
    st.requests.lock().unwrap().push(Recorded {
        authorization: headers
            .get("authorization")
            .and_then(|v| v.to_str().ok())
            .map(str::to_string),
        body,
    });
    let mode = st.mode.lock().unwrap().clone();
    let completion = |text: &str| json!({"choices": [{"message": {"role": "assistant", "content": text}}]});
    match mode {
        MockMode::Ok(text) => Json(completion(&text)).into_response(),
        MockMode::Status(code, body) => {
            (StatusCode::from_u16(code).unwrap(), body).into_response()
        }
        MockMode::Delay(d, text) => {
            tokio::time::sleep(d).await;
            Json(completion(&text)).into_response()
        }
        MockMode::Malformed => Json(json!({"unexpected": true})).into_response(),
    }
}

pub async fn start_mock_llm(mode: MockMode) -> MockLlm {
    let requests = Arc::new(Mutex::new(Vec::new()));
    let mode = Arc::new(Mutex::new(mode));
    let st = MockState { requests: requests.clone(), mode: mode.clone() };
    let app = Router::new().route("/v1/chat/completions", post(mock_handler)).with_state(st);
    let addr = start_router(app).await;
    MockLlm { base_url: format!("http://{addr}/v1"), requests, mode }
}
