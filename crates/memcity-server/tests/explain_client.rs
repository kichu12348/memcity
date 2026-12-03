mod common;

use common::*;
use memcity_core::{DiscoverySource, FunctionRecord, FunctionRole};
use memcity_server::disasm::disassemble_bytes;
use memcity_server::explain::{build_prompt, ExplainClient, ExplainError, MAX_PROMPT_INSTRUCTIONS};
use memcity_server::LlmConfig;
use std::time::Duration;

const KEY: &str = "sk-test-key-do-not-leak-7731";

fn sample_function() -> FunctionRecord {
    FunctionRecord {
        addr: 0x1000,
        size: 0x18,
        raw_name: "_ZN3foo3barE".into(),
        demangled_name: "foo::bar".into(),
        section_index: 0,
        role: FunctionRole::Export,
        entropy: 3.0,
        source: DiscoverySource::Symbol,
    }
}

fn client_for(base_url: &str, timeout: Duration) -> ExplainClient {
    let cfg = LlmConfig::new(Some(KEY.into()), base_url, "test-model").with_timeout(timeout);
    ExplainClient::new(&cfg).unwrap().expect("client")
}

#[test]
fn prompt_contains_every_required_field() {
    let (file, _) = synthetic_binary();
    let lookup = |a: u64| (a == F1).then(|| "helper_fn".to_string());
    let d = disassemble_bytes(0x1000, 0x18, &file[0x200..0x218], &lookup);
    let p = build_prompt(&sample_function(), ".text", &d);
    for needle in [
        "_ZN3foo3barE",
        "foo::bar",
        "0x1000",
        "24 bytes",
        ".text",
        "export",
        "helper_fn",
        "0x1020",
        "sub rsp",
    ] {
        assert!(p.contains(needle), "prompt is missing {needle:?}:\n{p}");
    }
}

#[test]
fn prompt_includes_at_most_2000_instructions() {
    let nops = vec![0x90u8; 3000];
    let d = disassemble_bytes(0x1000, 3000, &nops, &|_| None);
    assert_eq!(d.instructions.len(), 3000);
    let p = build_prompt(&sample_function(), ".text", &d);
    let listed = p.lines().filter(|l| l.starts_with("0x") && l.ends_with(": nop")).count();
    assert_eq!(listed, MAX_PROMPT_INSTRUCTIONS);
    assert_eq!(MAX_PROMPT_INSTRUCTIONS, 2000);
    assert!(p.contains("first 2000 of 3000"), "{p}");
    // The 2001st instruction (offset 2000 = 0x7d0) is not listed.
    assert!(p.contains("0x17cf: nop"));
    assert!(!p.contains("0x17d0: nop"));
}

#[test]
fn no_client_is_built_without_a_key() {
    assert!(ExplainClient::new(&LlmConfig::disabled()).unwrap().is_none());
    assert!(ExplainClient::new(&LlmConfig::new(Some(String::new()), "http://127.0.0.1:1", "m")).unwrap().is_none());
}

#[tokio::test]
async fn success_returns_the_message_content_and_sends_an_openai_request() {
    let mock = start_mock_llm(MockMode::Ok("  It frobnicates.  ".into())).await;
    // A trailing slash on the base URL must not produce `//chat/completions`.
    let client = client_for(&format!("{}/", mock.base_url), Duration::from_secs(10));
    let text = client.explain("what does it do?").await.unwrap();
    assert_eq!(text, "It frobnicates.");

    let reqs = mock.requests.lock().unwrap();
    assert_eq!(reqs.len(), 1);
    assert_eq!(reqs[0].authorization.as_deref(), Some(format!("Bearer {KEY}").as_str()));
    assert_eq!(reqs[0].body["model"], "test-model");
    let messages = reqs[0].body["messages"].as_array().unwrap();
    assert!(messages.iter().any(|m| m["role"] == "user" && m["content"] == "what does it do?"));
}

#[tokio::test]
async fn non_2xx_maps_to_a_status_error_with_a_truncated_body() {
    let long_body = "x".repeat(5000);
    let mock = start_mock_llm(MockMode::Status(500, long_body)).await;
    let err = client_for(&mock.base_url, Duration::from_secs(10)).explain("p").await.unwrap_err();
    match &err {
        ExplainError::Status { status, body } => {
            assert_eq!(*status, 500);
            assert!(body.len() < 300, "upstream body must be truncated, got {} bytes", body.len());
        }
        other => panic!("unexpected {other:?}"),
    }
    assert!(err.to_string().len() < 400);
}

#[tokio::test]
async fn an_upstream_error_that_echoes_the_key_is_scrubbed() {
    let mock = start_mock_llm(MockMode::Status(401, format!("bad key {KEY} rejected"))).await;
    let err = client_for(&mock.base_url, Duration::from_secs(10)).explain("p").await.unwrap_err();
    let text = format!("{err} {err:?}");
    assert!(!text.contains(KEY), "{text}");
    assert!(text.contains("401"));
}

#[tokio::test]
async fn a_slow_response_times_out() {
    let mock = start_mock_llm(MockMode::Delay(Duration::from_secs(5), "late".into())).await;
    let started = std::time::Instant::now();
    let err = client_for(&mock.base_url, Duration::from_millis(300)).explain("p").await.unwrap_err();
    assert_eq!(err, ExplainError::Timeout);
    assert!(started.elapsed() < Duration::from_secs(3));
}

#[tokio::test]
async fn a_body_without_choices_is_a_bad_response() {
    let mock = start_mock_llm(MockMode::Malformed).await;
    let err = client_for(&mock.base_url, Duration::from_secs(10)).explain("p").await.unwrap_err();
    assert!(matches!(err, ExplainError::BadResponse(_)), "{err:?}");
}

#[tokio::test]
async fn connection_failure_is_a_transport_error_without_the_key() {
    // Bind and drop a listener to get a port that nothing listens on.
    let port = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    let err = client_for(&format!("http://127.0.0.1:{port}/v1"), Duration::from_secs(5))
        .explain("p")
        .await
        .unwrap_err();
    assert!(matches!(err, ExplainError::Transport(_)), "{err:?}");
    assert!(!err.to_string().contains(KEY));
}
