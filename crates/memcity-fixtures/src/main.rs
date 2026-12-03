use std::path::PathBuf;
use std::process::ExitCode;

/// Usage: `memcity-fixtures [output-dir]` (default: `<workspace>/tests/fixtures`).
fn main() -> ExitCode {
    let dir = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(memcity_fixtures::default_fixture_dir);
    match memcity_fixtures::write_all(&dir) {
        Ok(()) => {
            println!("wrote {} and {} to {}", memcity_fixtures::PE_FILE_NAME, memcity_fixtures::ELF_FILE_NAME, dir.display());
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("error writing fixtures to {}: {e}", dir.display());
            ExitCode::from(1)
        }
    }
}
