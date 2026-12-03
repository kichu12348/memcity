mod common;

use common::*;
use memcity_server::LlmConfig;
use std::time::Duration;

const KEY: &str = "sk-route-key-must-never-appear-4242";

struct Rig {
    addr: std::net::SocketAddr,
    state: memcity_server::AppState,
    _dir: tempfile::TempDir,
}

async fn rig(llm: LlmConfig) -> Rig {
    let dir = tempfile::tempdir().unwrap();
    let (path, t1) = write_synthetic(dir.path());
    let state = state_for(&path, t1, llm);
    let addr = start(state.clone()).await;
    Rig { addr, state, _dir: dir }
}

async fn post(c: &reqwest::Client, addr: std::net::SocketAddr, path: &str) -> (u16, String) {
    let resp = c.post(format!("http://{addr}{path}")).send().await.unwrap();
    let status = resp.status().as_u16();
    (status, resp.text().await.unwrap())
}

fn json(s: &str) -> serde_json::Value {
    serde_json::from_str(s).unwrap_or_else(|e| panic!("not JSON ({e}): {s}"))
}

#[tokio::test]
async fn without_a_key_every_explain_request_is_503_and_nothing_is_contacted() {
    // Point at a live mock to prove it is never contacted even when the URL is reachable.
    let mock = start_mock_llm(MockMode::Ok("never".into())).await;
    let r = rig(LlmConfig::new(None, mock.base_url.clone(), "m")).await;
    let c = http();
    for path in [
        "/api/function/0x1000/explain",
        "/api/function/0x1020/explain",
        "/api/function/zzz/explain",
        "/api/function/0xdead/explain",
    ] {
        let (status, body) = post(&c, r.addr, path).await;
        assert_eq!(status, 503, "{path}");
        let v = json(&body);
        assert_eq!(v["error"]["code"], "llm_unavailable", "{path}");
    }
    assert_eq!(mock.count(), 0);
    assert!(!r.state.explain_client_built(), "no HTTP client may be built while the key is unset");
    assert_eq!(r.state.explain_cache_len(), 0);
    assert_eq!(r.state.disasm_cache_len(), 0, "no work is done for explain without a key");

    // llmAvailable reports false.
    let (_, city) = get_json(&c, &format!("http://{}/api/city", r.addr)).await;
    assert_eq!(city["llmAvailable"], false);
}

#[tokio::test]
async fn an_empty_key_is_the_same_as_no_key() {
    let r = rig(LlmConfig::new(Some(String::new()), "http://127.0.0.1:9/v1", "m")).await;
    let (status, body) = post(&http(), r.addr, "/api/function/0x1000/explain").await;
    assert_eq!(status, 503);
    assert_eq!(json(&body)["error"]["code"], "llm_unavailable");
    assert!(!r.state.explain_client_built());
}

#[tokio::test]
async fn explain_returns_text_and_the_second_call_is_a_cache_hit() {
    let mock = start_mock_llm(MockMode::Ok("This function sets things up.".into())).await;
    let r = rig(LlmConfig::new(Some(KEY.into()), mock.base_url.clone(), "route-model")).await;
    let c = http();
    assert!(!r.state.explain_client_built(), "client is built lazily");

    let (status, body) = post(&c, r.addr, "/api/function/0x1000/explain").await;
    assert_eq!(status, 200, "{body}");
    let v = json(&body);
    assert_eq!(v["addr"], "0x1000");
    assert_eq!(v["text"], "This function sets things up.");
    assert_eq!(v["cached"], false);
    assert_eq!(mock.count(), 1);
    assert_eq!(r.state.explain_cache_len(), 1);
    assert_eq!(r.state.disasm_cache_len(), 1, "Tier 2 result is cached by the explain path");

    // The prompt carried the function metadata and the model name.
    {
        let reqs = mock.requests.lock().unwrap();
        assert_eq!(reqs[0].body["model"], "route-model");
        let prompt = reqs[0].body["messages"].as_array().unwrap().iter()
            .find(|m| m["role"] == "user").unwrap()["content"].as_str().unwrap().to_string();
        for needle in ["entry_fn", "0x1000", ".text", "helper", "sub rsp"] {
            assert!(prompt.contains(needle), "missing {needle}: {prompt}");
        }
    }

    // Same function, other spelling of the address: still a hit, still exactly one upstream request.
    let (status, body) = post(&c, r.addr, "/api/function/1000/explain").await;
    assert_eq!(status, 200);
    let v2 = json(&body);
    assert_eq!(v2["cached"], true);
    assert_eq!(v2["text"], "This function sets things up.");
    assert_eq!(mock.count(), 1, "cache hit must not contact the LLM");

    // A different function is a miss.
    let (status, _) = post(&c, r.addr, "/api/function/0x1020/explain").await;
    assert_eq!(status, 200);
    assert_eq!(mock.count(), 2);

    // llmAvailable is true when a key is configured.
    let (_, city) = get_json(&c, &format!("http://{}/api/city", r.addr)).await;
    assert_eq!(city["llmAvailable"], true);
}

#[tokio::test]
async fn explain_reuses_a_cached_disassembly() {
    let mock = start_mock_llm(MockMode::Ok("ok".into())).await;
    let r = rig(LlmConfig::new(Some(KEY.into()), mock.base_url.clone(), "m")).await;
    let c = http();
    let (status, _) = get_json(&c, &format!("http://{}/api/function/0x1000/disasm", r.addr)).await;
    assert_eq!(status, 200);
    assert_eq!(r.state.disasm_cache_len(), 1);
    // The file may vanish: explain must use the cached Tier 2 result.
    std::fs::remove_file(r.state.input_path()).unwrap();
    let (status, body) = post(&c, r.addr, "/api/function/0x1000/explain").await;
    assert_eq!(status, 200, "{body}");
}

#[tokio::test]
async fn llm_failure_is_502_and_leaves_the_cache_unchanged() {
    let mock = start_mock_llm(MockMode::Status(500, format!("upstream exploded, key={KEY}"))).await;
    let r = rig(LlmConfig::new(Some(KEY.into()), mock.base_url.clone(), "m")).await;
    let c = http();

    let (status, body) = post(&c, r.addr, "/api/function/0x1000/explain").await;
    assert_eq!(status, 502, "{body}");
    let v = json(&body);
    assert_eq!(v["error"]["code"], "llm_failed");
    assert!(!body.contains(KEY), "response leaked the key: {body}");
    assert_eq!(r.state.explain_cache_len(), 0);
    assert_eq!(mock.count(), 1);

    // A retry after recovery contacts the LLM again and succeeds (nothing stale was cached).
    mock.set_mode(MockMode::Ok("recovered".into()));
    let (status, body) = post(&c, r.addr, "/api/function/0x1000/explain").await;
    assert_eq!(status, 200);
    let v = json(&body);
    assert_eq!(v["text"], "recovered");
    assert_eq!(v["cached"], false);
    assert_eq!(mock.count(), 2);
    assert_eq!(r.state.explain_cache_len(), 1);
}

#[tokio::test]
async fn timeout_and_malformed_replies_are_502() {
    let mock = start_mock_llm(MockMode::Delay(Duration::from_secs(5), "late".into())).await;
    let cfg = LlmConfig::new(Some(KEY.into()), mock.base_url.clone(), "m").with_timeout(Duration::from_millis(300));
    let r = rig(cfg).await;
    let c = http();
    let (status, body) = post(&c, r.addr, "/api/function/0x1000/explain").await;
    assert_eq!(status, 502);
    assert_eq!(json(&body)["error"]["code"], "llm_failed");
    assert!(!body.contains(KEY));

    mock.set_mode(MockMode::Malformed);
    let (status, body) = post(&c, r.addr, "/api/function/0x1000/explain").await;
    assert_eq!(status, 502);
    assert!(!body.contains(KEY));
    assert_eq!(r.state.explain_cache_len(), 0);
}

#[tokio::test]
async fn unreachable_endpoint_is_502() {
    let port = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    let r = rig(LlmConfig::new(Some(KEY.into()), format!("http://127.0.0.1:{port}/v1"), "m")).await;
    let (status, body) = post(&http(), r.addr, "/api/function/0x1000/explain").await;
    assert_eq!(status, 502);
    assert!(!body.contains(KEY));
}

#[tokio::test]
async fn address_errors_with_a_key_follow_the_contract() {
    let mock = start_mock_llm(MockMode::Ok("x".into())).await;
    let r = rig(LlmConfig::new(Some(KEY.into()), mock.base_url.clone(), "m")).await;
    let c = http();
    let (status, body) = post(&c, r.addr, "/api/function/nothex/explain").await;
    assert_eq!((status, json(&body)["error"]["code"].as_str().unwrap().to_string()), (400, "bad_address".into()));
    let (status, body) = post(&c, r.addr, "/api/function/0x1001/explain").await;
    assert_eq!((status, json(&body)["error"]["code"].as_str().unwrap().to_string()), (404, "unknown_function".into()));
    let (status, body) = post(&c, r.addr, "/api/function/0x2000/explain").await;
    assert_eq!((status, json(&body)["error"]["code"].as_str().unwrap().to_string()), (422, "no_bytes".into()));
    assert_eq!(mock.count(), 0, "no LLM call for invalid requests");
}

#[tokio::test]
async fn only_post_explain_triggers_contact() {
    let mock = start_mock_llm(MockMode::Ok("x".into())).await;
    let r = rig(LlmConfig::new(Some(KEY.into()), mock.base_url.clone(), "m")).await;
    let c = http();
    let _ = get_json(&c, &format!("http://{}/api/city", r.addr)).await;
    let _ = get_json(&c, &format!("http://{}/api/function/0x1000/disasm", r.addr)).await;
    let _ = get_json(&c, &format!("http://{}/api/function/0x1000/explain", r.addr)).await; // GET: not a route
    assert_eq!(mock.count(), 0);
    assert!(!r.state.explain_client_built());
}

#[tokio::test]
async fn the_key_is_absent_from_city_json_and_static_responses() {
    let mock = start_mock_llm(MockMode::Ok("x".into())).await;
    let r = rig(LlmConfig::new(Some(KEY.into()), mock.base_url.clone(), "m")).await;
    let c = http();
    for path in ["/api/city", "/api/function/0x1000/disasm", "/assets/buildings/manifest.json", "/api/nope", "/"] {
        let text = c.get(format!("http://{}{path}", r.addr)).send().await.unwrap().text().await.unwrap_or_default();
        assert!(!text.contains(KEY), "{path} leaked the key");
    }
}
