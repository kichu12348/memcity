mod common;

use common::*;
use memcity_server::{ErrorBody, LlmConfig};

async fn setup() -> (std::net::SocketAddr, tempfile::TempDir, std::path::PathBuf, memcity_server::AppState) {
    let dir = tempfile::tempdir().unwrap();
    let (path, t1) = write_synthetic(dir.path());
    let state = state_for(&path, t1, LlmConfig::disabled());
    let addr = start(state.clone()).await;
    (addr, dir, path, state)
}

async fn error_of(c: &reqwest::Client, url: &str) -> (u16, ErrorBody) {
    let resp = c.get(url).send().await.unwrap();
    let status = resp.status().as_u16();
    assert_eq!(resp.headers()["content-type"], "application/json");
    (status, resp.json().await.unwrap())
}

#[tokio::test]
async fn known_function_returns_instructions_and_call_targets() {
    let (addr, _dir, _path, _s) = setup().await;
    let c = http();
    let (status, v) = get_json(&c, &format!("http://{addr}/api/function/0x1000/disasm")).await;
    assert_eq!(status, 200);
    assert_eq!(v["addr"], "0x1000");
    assert_eq!(v["size"], "0x18");
    assert_eq!(v["truncated"], false);
    assert_eq!(v["decodedBytes"], 24);
    assert_eq!(v["instructions"].as_array().unwrap().len(), 6);
    assert_eq!(v["callTargets"][0]["addr"], "0x1020");
    assert_eq!(v["callTargets"][0]["isKnownFunction"], true);
    assert_eq!(v["callTargets"][0]["name"], "helper");
    assert_eq!(v["callTargets"][1]["addr"], "0x1800");
    assert_eq!(v["callTargets"][1]["isKnownFunction"], false);

    // The address may be written without the prefix, in upper case, or with leading zeros.
    for form in ["1000", "0X1000", "0x0001000"] {
        let (status, v2) = get_json(&c, &format!("http://{addr}/api/function/{form}/disasm")).await;
        assert_eq!(status, 200, "{form}");
        assert_eq!(v2, v);
    }
}

#[tokio::test]
async fn bad_address_is_400() {
    let (addr, _dir, _p, _s) = setup().await;
    let c = http();
    for bad in ["zzz", "0x", "0xg1", "10000000000000000", "12-34", "0x0x1000"] {
        let (status, body) = error_of(&c, &format!("http://{addr}/api/function/{bad}/disasm")).await;
        assert_eq!(status, 400, "{bad}");
        assert_eq!(body.error.code, "bad_address", "{bad}");
        assert!(!body.error.message.is_empty());
    }
}

#[tokio::test]
async fn unknown_function_is_404() {
    let (addr, _dir, _p, _s) = setup().await;
    let c = http();
    // Inside a function but not its start, and far away.
    for unknown in ["0x1001", "0xdeadbeef", "0x0"] {
        let (status, body) = error_of(&c, &format!("http://{addr}/api/function/{unknown}/disasm")).await;
        assert_eq!(status, 404, "{unknown}");
        assert_eq!(body.error.code, "unknown_function", "{unknown}");
    }
}

#[tokio::test]
async fn function_without_file_bytes_is_422() {
    let (addr, _dir, _p, state) = setup().await;
    let c = http();
    let (status, body) = error_of(&c, &format!("http://{addr}/api/function/0x2000/disasm")).await;
    assert_eq!(status, 422);
    assert_eq!(body.error.code, "no_bytes");
    assert!(body.error.message.contains("no bytes on disk"), "{}", body.error.message);
    assert_eq!(state.disasm_cache_len(), 0, "failures are not cached");
}

#[tokio::test]
async fn invalid_instruction_is_reported_as_bad() {
    let (addr, _dir, _p, _s) = setup().await;
    let c = http();
    let (status, v) = get_json(&c, &format!("http://{addr}/api/function/0x1030/disasm")).await;
    assert_eq!(status, 200);
    assert_eq!(v["instructions"][0]["text"], "(bad)");
    assert_eq!(v["instructions"][0]["bytes"], "06");
    assert_eq!(v["instructions"][1]["text"], "nop");
}

#[tokio::test]
async fn cached_result_is_served_after_the_input_file_is_deleted() {
    let (addr, _dir, path, state) = setup().await;
    let c = http();
    let url = format!("http://{addr}/api/function/0x1000/disasm");
    let (s1, first) = get_json(&c, &url).await;
    assert_eq!(s1, 200);
    assert_eq!(state.disasm_cache_len(), 1);

    std::fs::remove_file(&path).unwrap();
    let (s2, second) = get_json(&c, &url).await;
    assert_eq!(s2, 200, "cache hit must not touch the file");
    assert_eq!(first, second);

    // An uncached function now fails because the file is gone, which proves the file is what was bypassed.
    let (s3, body) = get_json(&c, &format!("http://{addr}/api/function/0x1020/disasm")).await;
    assert_eq!(s3, 500);
    assert_eq!(body["error"]["code"], "internal");
}

#[tokio::test]
async fn only_the_functions_bytes_are_read() {
    // Everything outside the function range is garbage: the result must not depend on it.
    let dir = tempfile::tempdir().unwrap();
    let (path, t1) = write_synthetic(dir.path());
    let mut bytes = std::fs::read(&path).unwrap();
    for b in bytes[..0x200].iter_mut() {
        *b = 0xff;
    }
    for b in bytes[0x200 + 0x18..].iter_mut() {
        *b = 0xcc;
    }
    std::fs::write(&path, bytes).unwrap();
    let addr = start(state_for(&path, t1, LlmConfig::disabled())).await;
    let (status, v) = get_json(&http(), &format!("http://{addr}/api/function/0x1000/disasm")).await;
    assert_eq!(status, 200);
    assert_eq!(v["instructions"].as_array().unwrap().len(), 6);
    assert_eq!(v["decodedBytes"], 24);
}

#[tokio::test]
async fn large_function_is_truncated_at_the_cap() {
    let dir = tempfile::tempdir().unwrap();
    let (_, mut t1) = synthetic_binary();
    // A 100 000-byte function of NOPs in a section that stores all of it.
    let mut file = vec![0u8; 0x200];
    file.extend(std::iter::repeat_n(0x90u8, 100_000));
    let path = dir.path().join("big.bin");
    std::fs::write(&path, file).unwrap();
    t1.sections[0].vsize = 100_000;
    t1.sections[0].file_size = 100_000;
    t1.functions[0].size = 100_000;
    t1.functions.truncate(1);
    let addr = start(state_for(&path, t1, LlmConfig::disabled())).await;
    let (status, v) = get_json(&http(), &format!("http://{addr}/api/function/0x1000/disasm")).await;
    assert_eq!(status, 200);
    assert_eq!(v["truncated"], true);
    assert_eq!(v["decodedBytes"], 65_536);
    assert_eq!(v["size"], "0x186a0");
    assert_eq!(v["instructions"].as_array().unwrap().len(), 65_536);
}


