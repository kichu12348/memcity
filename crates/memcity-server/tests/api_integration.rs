//! API integration test (Req 22.8): start the Server in-process on each generated fixture,
//! on an ephemeral loopback port, and exercise the real HTTP API.
mod common;

use common::*;
use memcity_server::{AppState, LlmConfig};
use serde_json::Value;
use std::collections::BTreeSet;

/// `^0x[0-9a-f]+$`
fn is_hex_addr(s: &str) -> bool {
    s.strip_prefix("0x")
        .is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
}

const ADDRESS_KEYS: [&str; 7] = ["addr", "size", "vaddr", "vsize", "fileOffset", "fileSize", "entryAddr"];

/// Every value under an address-valued key, anywhere in the document, must be lowercase 0x hex.
fn check_hex_everywhere(v: &Value, path: &str, seen: &mut usize) {
    match v {
        Value::Object(map) => {
            for (k, child) in map {
                let here = format!("{path}.{k}");
                if ADDRESS_KEYS.contains(&k.as_str()) {
                    match child {
                        Value::String(s) => {
                            assert!(is_hex_addr(s), "{here} = {s:?} is not ^0x[0-9a-f]+$");
                            *seen += 1;
                        }
                        Value::Null => assert_eq!(k, "entryAddr", "{here} is null"),
                        other => panic!("{here} must be a hex string, got {other}"),
                    }
                } else {
                    check_hex_everywhere(child, &here, seen);
                }
            }
        }
        Value::Array(items) => {
            for (i, child) in items.iter().enumerate() {
                check_hex_everywhere(child, &format!("{path}[{i}]"), seen);
            }
        }
        _ => {}
    }
}

fn keys(v: &Value) -> BTreeSet<String> {
    v.as_object().expect("object").keys().cloned().collect()
}

fn set(items: &[&str]) -> BTreeSet<String> {
    items.iter().map(|s| s.to_string()).collect()
}

async fn check_fixture(file_name: &str) {
    let path = fixtures_dir().join(file_name);
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let tier1 = memcity_core::parse(&bytes).unwrap_or_else(|e| panic!("{file_name}: {e}"));
    let state = AppState::new(tier1.clone(), &path, LlmConfig::disabled()).expect("state");
    let addr = start(state).await;
    let c = http();
    let base = format!("http://{addr}");

    // ---- GET /api/city ----
    let resp = c.get(format!("{base}/api/city")).send().await.unwrap();
    assert_eq!(resp.status().as_u16(), 200, "{file_name}");
    let ct = resp.headers()["content-type"].to_str().unwrap().to_string();
    assert!(ct.starts_with("application/json"), "{file_name}: content-type {ct}");
    let first = resp.bytes().await.unwrap();
    let city: Value = serde_json::from_slice(&first).unwrap();

    assert_eq!(
        keys(&city),
        set(&["sections", "functions", "functionsTotal", "strings", "stringsTotal", "warnings", "entryAddr", "layout", "llmAvailable"]),
        "{file_name}: top-level keys"
    );
    assert_eq!(
        keys(&city["layout"]),
        set(&["districts", "buildings", "stacks", "props", "roads"]),
        "{file_name}: layout keys"
    );
    assert_eq!(city["llmAvailable"], false, "{file_name}: no key configured");
    assert!(city["stringsTotal"].is_u64() && city["warnings"].is_u64());

    let sections = city["sections"].as_array().unwrap();
    let functions = city["functions"].as_array().unwrap();
    let strings = city["strings"].as_array().unwrap();
    assert!(!sections.is_empty() && !functions.is_empty() && strings.len() >= 2, "{file_name}");
    assert_eq!(functions.len(), tier1.functions.len());
    assert_eq!(sections.len(), tier1.sections.len());
    assert_eq!(
        keys(&sections[0]),
        set(&["name", "vaddr", "vsize", "fileOffset", "fileSize", "sectionType", "flags"])
    );
    assert_eq!(
        keys(&functions[0]),
        set(&["addr", "size", "rawName", "demangledName", "sectionIndex", "role", "entropy", "source"])
    );
    assert_eq!(keys(&strings[0]), set(&["addr", "sectionIndex", "text", "truncated"]));
    assert!(city["entryAddr"].is_string(), "{file_name}: fixtures have an entry point");

    // Functions ascend by address.
    let addrs: Vec<u64> = functions
        .iter()
        .map(|f| u64::from_str_radix(&f["addr"].as_str().unwrap()[2..], 16).unwrap())
        .collect();
    assert!(addrs.windows(2).all(|w| w[0] < w[1]), "{file_name}: functions ascending");

    let mut hex_values = 0;
    check_hex_everywhere(&city, "$", &mut hex_values);
    assert!(hex_values > 10, "{file_name}: checked {hex_values} address values");

    // Layout is populated and refers to real functions.
    let layout = &city["layout"];
    assert!(!layout["districts"].as_array().unwrap().is_empty(), "{file_name}: districts");
    assert!(!layout["buildings"].as_array().unwrap().is_empty(), "{file_name}: buildings");
    for b in layout["buildings"].as_array().unwrap() {
        if let Some(i) = b["funcIndex"].as_u64() {
            assert!((i as usize) < functions.len());
        }
    }

    // Byte-identical across requests (City_JSON is computed once).
    let second = c.get(format!("{base}/api/city")).send().await.unwrap().bytes().await.unwrap();
    assert_eq!(first, second, "{file_name}: /api/city bytes differ between requests");

    // ---- GET /api/function/{addr}/disasm ----
    let mut found_known_call = false;
    let mut disassembled = 0;
    for f in functions {
        let a = f["addr"].as_str().unwrap();
        let resp = c.get(format!("{base}/api/function/{a}/disasm")).send().await.unwrap();
        let status = resp.status().as_u16();
        let body: Value = resp.json().await.unwrap();
        if status != 200 {
            assert_eq!(status, 422, "{file_name} {a}: {body}");
            assert_eq!(body["error"]["code"], "no_bytes");
            continue;
        }
        disassembled += 1;
        assert_eq!(body["addr"], f["addr"]);
        assert_eq!(body["size"], f["size"]);
        let ins = body["instructions"].as_array().unwrap();
        assert!(!ins.is_empty(), "{file_name} {a}");
        assert_eq!(ins[0]["addr"], f["addr"], "first instruction sits at the function address");
        for i in ins {
            assert!(is_hex_addr(i["addr"].as_str().unwrap()));
            let b = i["bytes"].as_str().unwrap();
            assert!(!b.is_empty() && b.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)), "{b}");
            assert!(!i["text"].as_str().unwrap().is_empty());
        }
        for t in body["callTargets"].as_array().unwrap() {
            assert!(is_hex_addr(t["addr"].as_str().unwrap()));
            if t["isKnownFunction"] == true {
                let callee = functions
                    .iter()
                    .find(|g| g["addr"] == t["addr"])
                    .unwrap_or_else(|| panic!("{file_name}: flagged-known target {} is not a function", t["addr"]));
                assert_eq!(t["name"], callee["demangledName"], "{file_name}: callee name");
                assert!(t["name"].as_str().is_some_and(|n| !n.is_empty()));
                found_known_call = true;
            } else {
                assert!(t["name"].is_null());
            }
        }
    }
    assert!(disassembled > 0, "{file_name}: nothing could be disassembled");
    assert!(
        found_known_call,
        "{file_name}: the fixture's direct call must be reported as a known target with its name"
    );

    // ---- Error handling and offline mode ----
    let resp = c.get(format!("{base}/api/function/0x1/disasm")).send().await.unwrap();
    assert_eq!(resp.status().as_u16(), 404);
    let resp = c.get(format!("{base}/api/function/not-hex/disasm")).send().await.unwrap();
    assert_eq!(resp.status().as_u16(), 400);
    let resp = c.post(format!("{base}/api/function/{}/explain", functions[0]["addr"].as_str().unwrap())).send().await.unwrap();
    assert_eq!(resp.status().as_u16(), 503);
    let resp = c.get(format!("{base}/api/unknown")).send().await.unwrap();
    assert_eq!(resp.status().as_u16(), 404);
}

#[tokio::test]
async fn pe_fixture_city_and_disasm() {
    check_fixture("sample.exe").await;
}

#[tokio::test]
async fn elf_fixture_city_and_disasm() {
    check_fixture("sample.elf").await;
}
