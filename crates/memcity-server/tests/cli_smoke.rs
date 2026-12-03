//! Spawns the real `memcity` binary on a fixture (headless: MEMCITY_NO_BROWSER) and talks to it.
mod common;

use common::*;
use std::io::{BufRead, BufReader, Read};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

const BIN: &str = env!("CARGO_BIN_EXE_memcity");
const SECRET: &str = "smoke-secret-key-9911";

struct Running {
    child: Child,
    url: String,
    port: u16,
    lines: mpsc::Receiver<String>,
}

fn spawn(fixture: &str, with_key: bool) -> Running {
    let mut cmd = Command::new(BIN);
    cmd.arg(fixtures_dir().join(fixture))
        .env("MEMCITY_NO_BROWSER", "1")
        // A key baked in at build time must not change what these tests observe.
        .env("MEMCITY_NO_EMBEDDED_LLM", "1")
        .env_remove("LLM_BASE_URL")
        .env_remove("LLM_MODEL")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if with_key {
        // Point at a closed port so nothing external can ever be contacted.
        cmd.env("LLM_API_KEY", SECRET).env("LLM_BASE_URL", "http://127.0.0.1:9/v1");
    } else {
        cmd.env_remove("LLM_API_KEY");
    }
    let mut child = cmd.spawn().expect("spawn memcity");
    let stdout = child.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    let url = rx.recv_timeout(Duration::from_secs(30)).expect("memcity printed no URL line");
    let port = url
        .strip_prefix("http://127.0.0.1:")
        .and_then(|r| r.strip_suffix('/'))
        .and_then(|p| p.parse::<u16>().ok())
        .unwrap_or_else(|| panic!("unexpected first stdout line: {url:?}"));
    Running { child, url, port, lines: rx }
}

impl Running {
    /// Kills the process and returns everything it printed (stdout rest, stderr).
    fn finish(mut self) -> (String, String) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let mut out = String::new();
        while let Ok(l) = self.lines.recv_timeout(Duration::from_millis(200)) {
            out.push_str(&l);
            out.push('\n');
        }
        let mut err = String::new();
        if let Some(mut e) = self.child.stderr.take() {
            let _ = e.read_to_string(&mut err);
        }
        (out, err)
    }
}

#[tokio::test]
async fn binary_serves_the_city_prints_the_url_and_never_prints_the_key() {
    let _hold_default_port = std::net::TcpListener::bind("127.0.0.1:7878");
    let run = spawn("sample.elf", true);
    // Either the default port was held by us (so the fallback was used) or by someone else.
    assert_ne!(run.port, 7878, "the default port is occupied, so the server must fall back");

    let c = http();
    let (status, city) = get_json(&c, &format!("{}api/city", run.url)).await;
    assert_eq!(status, 200);
    assert_eq!(city["llmAvailable"], true);
    assert!(!city["functions"].as_array().unwrap().is_empty());

    let (out, err) = run.finish();
    assert!(!out.contains(SECRET) && !err.contains(SECRET), "key leaked:\nstdout={out}\nstderr={err}");
}

#[tokio::test]
async fn binary_without_key_reports_llm_unavailable() {
    let run = spawn("sample.exe", false);
    let c = http();
    let (_, city) = get_json(&c, &format!("{}api/city", run.url)).await;
    assert_eq!(city["llmAvailable"], false);
    let resp = c.post(format!("{}api/function/0x1000/explain", run.url)).send().await.unwrap();
    assert_eq!(resp.status().as_u16(), 503);
    let (_out, err) = run.finish();
    assert!(!err.to_lowercase().contains("panicked"), "stderr: {err}");
}

