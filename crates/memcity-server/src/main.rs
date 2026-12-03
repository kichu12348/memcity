use memcity_core::ParseError;
use memcity_server::{serve_with_shutdown, AppState, LlmConfig};
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use tokio::net::TcpListener;

const DEFAULT_PORT: u16 = 7878;

fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    let (Some(path), None) = (args.next(), args.next()) else {
        eprintln!("usage: memcity <path-to-binary>");
        return ExitCode::from(2);
    };
    let path = PathBuf::from(path);

    let bytes = match std::fs::read(&path) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("error: cannot read {}: {e}", path.display());
            return ExitCode::from(1);
        }
    };

    let tier1 = match memcity_core::parse(&bytes) {
        Ok(t) => t,
        Err(ParseError::UnsupportedFormat(what)) => {
            eprintln!("error: {}: unsupported format: {what}", path.display());
            return ExitCode::from(1);
        }
        Err(e) => {
            eprintln!("error: {}: {e}", path.display());
            return ExitCode::from(1);
        }
    };
    drop(bytes);

    // The key is read once here and never printed.
    let llm = LlmConfig::from_env();
    let state = match AppState::new(tier1, &path, llm) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::from(1);
        }
    };

    let runtime = match tokio::runtime::Builder::new_multi_thread().enable_all().build() {
        Ok(r) => r,
        Err(e) => {
            eprintln!("error: cannot start async runtime: {e}");
            return ExitCode::from(1);
        }
    };
    runtime.block_on(run(state))
}

async fn run(state: AppState) -> ExitCode {
    // Loopback only: 127.0.0.1:7878, else any free port on 127.0.0.1.
    let listener = match TcpListener::bind(("127.0.0.1", DEFAULT_PORT)).await {
        Ok(l) => l,
        Err(_) => match TcpListener::bind(("127.0.0.1", 0)).await {
            Ok(l) => l,
            Err(e) => {
                eprintln!("error: cannot bind 127.0.0.1: {e}");
                return ExitCode::from(1);
            }
        },
    };
    let port = match listener.local_addr() {
        Ok(a) => a.port(),
        Err(e) => {
            eprintln!("error: cannot read local address: {e}");
            return ExitCode::from(1);
        }
    };
    let url = format!("http://127.0.0.1:{port}/");
    println!("{url}");
    let _ = std::io::stdout().flush();

    let skip_browser = std::env::var_os("MEMCITY_NO_BROWSER").is_some_and(|v| !v.is_empty());
    if !skip_browser {
        if let Err(e) = open::that(&url) {
            eprintln!("warning: could not open the browser ({e}); open {url} manually");
        }
    }

    let shutdown = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    match serve_with_shutdown(listener, state, shutdown).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: server failed: {e}");
            ExitCode::from(1)
        }
    }
}
