//! Fixture_Generator: writes minimal valid PE32+ x86-64 and ELF64 x86-64 test binaries byte by
//! byte (no C compiler, no timestamps, no randomness). Output is committed under `tests/fixtures/`.
//!
//! The `FUNCTIONS` / `STRINGS` tables in [`pe`] and [`elf`] are the expected parser results and are
//! asserted by `crates/memcity-core/tests/parser_fixtures.rs`.
pub mod code;
pub mod elf;
pub mod pe;

use std::io;
use std::path::{Path, PathBuf};

/// Expected `FunctionRecord` of a fixture function. `role` / `source` use the JSON spelling.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExpectedFn {
    pub addr: u64,
    pub size: u64,
    pub raw_name: &'static str,
    pub demangled_name: &'static str,
    pub role: &'static str,
    pub source: &'static str,
}

/// Expected rodata `StringRecord` (address and text).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExpectedString {
    pub addr: u64,
    pub text: &'static str,
}

pub const PE_FILE_NAME: &str = "sample.exe";
pub const ELF_FILE_NAME: &str = "sample.elf";

/// `<workspace>/tests/fixtures`.
pub fn default_fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("tests").join("fixtures")
}

/// Write `sample.exe` and `sample.elf` into `dir` (created if missing).
pub fn write_all(dir: &Path) -> io::Result<()> {
    std::fs::create_dir_all(dir)?;
    std::fs::write(dir.join(PE_FILE_NAME), pe::build())?;
    std::fs::write(dir.join(ELF_FILE_NAME), elf::build())?;
    Ok(())
}
