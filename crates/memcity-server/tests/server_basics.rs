mod common;

use axum::routing::get;
use axum::Router;
use common::*;
use memcity_server::{ErrorBody, LlmConfig, LlmKey};
use std::path::Path;
use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_memcity");

fn repo_root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

// ---- CLI exit codes (Req 1.8, 1.9, 1.10) ----

#[test]
fn cli_without_arguments_prints_usage_and_exits_2() {
    let out = Command::new(BIN).env("MEMCITY_NO_BROWSER", "1").output().expect("spawn");
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("memcity <path-to-binary>"), "stderr: {err}");
}

#[test]
fn cli_with_two_arguments_exits_2() {
    let out = Command::new(BIN).args(["a", "b"]).output().expect("spawn");
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn cli_unreadable_input_names_path_and_exits_1() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("does-not-exist.exe");
    let out = Command::new(BIN).arg(&missing).output().expect("spawn");
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("does-not-exist.exe"), "stderr: {err}");
}

#[test]
fn cli_unsupported_format_exits_1_with_message() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("notes.txt");
    std::fs::write(&p, b"this is definitely not an executable").unwrap();
    let out = Command::new(BIN).arg(&p).output().expect("spawn");
    assert_eq!(out.status.code(), Some(1), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let err = String::from_utf8_lossy(&out.stderr).to_lowercase();
    assert!(err.contains("unsupported") || err.contains("format"), "stderr: {err}");
}

// ---- LlmKey redaction (Req 15.10) ----

#[test]
fn llm_key_debug_and_display_are_redacted() {
    let key = LlmKey::new("sk-super-secret-123").unwrap();
    assert!(!format!("{key:?}").contains("secret"));
    assert!(!format!("{key}").contains("secret"));
    assert!(!format!("{key:#?}").contains("secret"));
    let cfg = LlmConfig::new(Some("sk-super-secret-123".into()), "http://x/v1", "m");
    assert!(cfg.llm_available());
    assert!(!format!("{cfg:?}").contains("secret"));
    assert!(!format!("{cfg:#?}").contains("secret"));
    assert_eq!(key.scrub("a sk-super-secret-123 b"), "a [redacted] b");
}

#[test]
fn empty_or_missing_key_means_unavailable() {
    assert!(LlmKey::new("").is_none());
    assert!(!LlmConfig::new(Some(String::new()), "http://x", "m").llm_available());
    assert!(!LlmConfig::new(None, "http://x", "m").llm_available());
    assert!(!LlmConfig::disabled().llm_available());
}

#[test]
fn llm_defaults_and_url_building() {
    let d = LlmConfig::disabled();
    assert_eq!(d.base_url, "https://openrouter.ai/api/v1");
    assert_eq!(d.model, "baidu/ernie-5.5-flash-preview:free");
    assert_eq!(d.timeout.as_secs(), 60);
    let c = LlmConfig::new(Some("k".into()), "http://127.0.0.1:1/v1/", "m");
    assert_eq!(c.chat_completions_url(), "http://127.0.0.1:1/v1/chat/completions");
}

// ---- Router behavior ----

async fn synthetic_server() -> (std::net::SocketAddr, tempfile::TempDir, memcity_server::AppState) {
    let dir = tempfile::tempdir().unwrap();
    let (path, t1) = write_synthetic(dir.path());
    let state = state_for(&path, t1, LlmConfig::disabled());
    let addr = start(state.clone()).await;
    (addr, dir, state)
}

#[tokio::test]
async fn unknown_api_route_is_404_error_body() {
    let (addr, _dir, _s) = synthetic_server().await;
    let c = http();
    for path in ["/api/x", "/api", "/api/function", "/api/function/0x1000", "/api/city/extra"] {
        let resp = c.get(format!("http://{addr}{path}")).send().await.unwrap();
        assert_eq!(resp.status().as_u16(), 404, "{path}");
        assert_eq!(resp.headers()["content-type"], "application/json", "{path}");
        let body: ErrorBody = resp.json().await.unwrap();
        assert_eq!(body.error.code, "not_found", "{path}");
        assert!(!body.error.message.is_empty());
    }
    // Wrong method on a known API path is also an Error_Body 404.
    let resp = c.post(format!("http://{addr}/api/city")).send().await.unwrap();
    assert_eq!(resp.status().as_u16(), 404);
    let body: ErrorBody = resp.json().await.unwrap();
    assert_eq!(body.error.code, "not_found");
}

#[tokio::test]
async fn panicking_handler_yields_500_and_server_keeps_serving() {
    let dir = tempfile::tempdir().unwrap();
    let (path, t1) = write_synthetic(dir.path());
    let state = state_for(&path, t1, LlmConfig::disabled());
    async fn boom() -> &'static str {
        panic!("test-only panic");
    }
    let extra = Router::new().route("/__panic", get(boom));
    let addr = start_router(memcity_server::build_router_with_extra(state, extra)).await;
    let c = http();

    for _ in 0..2 {
        let resp = c.get(format!("http://{addr}/__panic")).send().await.unwrap();
        assert_eq!(resp.status().as_u16(), 500);
        let body: ErrorBody = resp.json().await.unwrap();
        assert_eq!(body.error.code, "internal");
        let ok = c.get(format!("http://{addr}/api/city")).send().await.unwrap();
        assert_eq!(ok.status().as_u16(), 200);
    }
}

#[tokio::test]
async fn city_is_served_from_one_cached_buffer() {
    let (addr, _dir, state) = synthetic_server().await;
    let c = http();
    let a = c.get(format!("http://{addr}/api/city")).send().await.unwrap();
    assert_eq!(a.status().as_u16(), 200);
    assert_eq!(a.headers()["content-type"], "application/json");
    let a = a.bytes().await.unwrap();
    let b = c.get(format!("http://{addr}/api/city")).send().await.unwrap().bytes().await.unwrap();
    assert_eq!(a, b);
    assert_eq!(&a[..], &state.city_json()[..]);
    let v: serde_json::Value = serde_json::from_slice(&a).unwrap();
    assert_eq!(v["llmAvailable"], false);
    assert_eq!(v["entryAddr"], "0x1000");
    assert_eq!(v["functions"][0]["addr"], "0x1000");
}

// ---- Embedded static files (Req 2.1, 2.6) ----

#[tokio::test]
async fn serves_manifests_and_glb_with_correct_content_types() {
    let (addr, _dir, _s) = synthetic_server().await;
    let c = http();
    for kind in ["buildings", "props", "streetkit"] {
        let url = format!("http://{addr}/assets/{kind}/manifest.json");
        let resp = c.get(&url).send().await.unwrap();
        assert_eq!(resp.status().as_u16(), 200, "{url}");
        assert_eq!(resp.headers()["content-type"], "application/json");
        let served = resp.bytes().await.unwrap();
        let on_disk = std::fs::read(repo_root().join(format!("assets/{kind}/manifest.json"))).unwrap();
        assert_eq!(&served[..], &on_disk[..], "manifest served verbatim");
    }
    for (kind, file) in [("buildings", "shack.glb"), ("buildings", "tier_roof.glb"), ("props", "prop_pumpkin.glb"), ("streetkit", "vehicle_frankenrod.glb")] {
        let url = format!("http://{addr}/assets/{kind}/{file}");
        let resp = c.get(&url).send().await.unwrap();
        assert_eq!(resp.status().as_u16(), 200, "{url}");
        assert_eq!(resp.headers()["content-type"], "model/gltf-binary");
        let served = resp.bytes().await.unwrap();
        let on_disk = std::fs::read(repo_root().join(format!("assets/{kind}/{file}"))).unwrap();
        assert_eq!(&served[..4], b"glTF");
        assert_eq!(&served[..], &on_disk[..]);
    }
}

#[tokio::test]
async fn non_glb_asset_files_are_never_served() {
    let (addr, _dir, _s) = synthetic_server().await;
    let c = http();
    for path in [
        "/assets/buildings/build_phase1.py",
        "/assets/buildings/lineup.png",
        "/assets/buildings/lineup_all.blend",
        "/assets/props/build_props.py",
        "/assets/props/lineup.png",
        "/assets/streetkit/build_frankenrod.py",
        "/assets/streetkit/vehicle_frankenrod.png",
        "/assets/props/missing.glb",
        "/assets/buildings/",
    ] {
        let resp = c.get(format!("http://{addr}{path}")).send().await.unwrap();
        assert_eq!(resp.status().as_u16(), 404, "{path}");
    }
}

#[tokio::test]
async fn root_and_spa_routes_serve_index_html_when_the_frontend_is_built() {
    let (addr, _dir, _s) = synthetic_server().await;
    let c = http();
    let index = repo_root().join("frontend/dist/index.html");
    let root = c.get(format!("http://{addr}/")).send().await.unwrap();
    let spa = c.get(format!("http://{addr}/some/client/route")).send().await.unwrap();
    if index.exists() {
        assert_eq!(root.status().as_u16(), 200);
        assert!(root.headers()["content-type"].to_str().unwrap().starts_with("text/html"));
        assert_eq!(spa.status().as_u16(), 200);
        let missing_file = c.get(format!("http://{addr}/definitely-missing.js")).send().await.unwrap();
        assert_eq!(missing_file.status().as_u16(), 404);
    } else {
        // Frontend not built yet: a clear 404 rather than a fallback page.
        assert_eq!(root.status().as_u16(), 404);
        assert_eq!(spa.status().as_u16(), 404);
    }
}

#[test]
fn embedded_manifests_parse() {
    let (b, p) = memcity_server::server::embedded_manifests().expect("manifests");
    assert!(b.asset("shack").is_some());
    assert!(p.prop("prop_pumpkin").is_some());
}

#[test]
fn content_types() {
    use memcity_server::embed::content_type;
    assert_eq!(content_type("a/b.glb"), "model/gltf-binary");
    assert_eq!(content_type("manifest.json"), "application/json");
    assert!(content_type("index.html").starts_with("text/html"));
    assert!(content_type("index-abc.js").starts_with("text/javascript"));
    assert!(content_type("x.css").starts_with("text/css"));
    assert_eq!(content_type("x.wasm"), "application/wasm");
    assert_eq!(content_type("noext"), "application/octet-stream");
}

#[tokio::test]
async fn path_traversal_is_rejected() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let (addr, _dir, _s) = synthetic_server().await;
    for path in ["/assets/buildings/../props/manifest.json", "/../Cargo.toml", "/assets/props/..\\manifest.json"] {
        let mut s = tokio::net::TcpStream::connect(addr).await.unwrap();
        let req = format!("GET {path} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
        s.write_all(req.as_bytes()).await.unwrap();
        let mut out = Vec::new();
        s.read_to_end(&mut out).await.unwrap();
        let head = String::from_utf8_lossy(&out);
        assert!(head.starts_with("HTTP/1.1 404") || head.starts_with("HTTP/1.1 400"), "{path}: {head}");
    }
}
