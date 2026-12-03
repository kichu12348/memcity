//! Fixture determinism (task 4.5): generating twice yields identical bytes, equal to the committed files.
use std::path::{Path, PathBuf};
use std::process::Command;

fn temp_dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("memcity-fixtures-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn read(dir: &Path, name: &str) -> Vec<u8> {
    std::fs::read(dir.join(name)).unwrap_or_else(|e| panic!("read {name} in {}: {e}", dir.display()))
}

#[test]
fn library_output_is_deterministic_and_matches_committed_files() {
    let a = temp_dir("lib-a");
    let b = temp_dir("lib-b");
    memcity_fixtures::write_all(&a).unwrap();
    memcity_fixtures::write_all(&b).unwrap();
    let committed = memcity_fixtures::default_fixture_dir();
    for name in [memcity_fixtures::PE_FILE_NAME, memcity_fixtures::ELF_FILE_NAME] {
        let first = read(&a, name);
        assert!(!first.is_empty());
        assert_eq!(first, read(&b, name), "{name}: two runs differ");
        assert_eq!(first, read(&committed, name), "{name}: differs from committed fixture; run `cargo run -p memcity-fixtures`");
    }
    let _ = std::fs::remove_dir_all(&a);
    let _ = std::fs::remove_dir_all(&b);
}

#[test]
fn binary_output_is_deterministic_and_matches_committed_files() {
    let exe = env!("CARGO_BIN_EXE_memcity-fixtures");
    let a = temp_dir("bin-a");
    let b = temp_dir("bin-b");
    for d in [&a, &b] {
        let st = Command::new(exe).arg(d).status().expect("run memcity-fixtures");
        assert!(st.success());
    }
    let committed = memcity_fixtures::default_fixture_dir();
    for name in [memcity_fixtures::PE_FILE_NAME, memcity_fixtures::ELF_FILE_NAME] {
        let first = read(&a, name);
        assert_eq!(first, read(&b, name));
        assert_eq!(first, read(&committed, name));
    }
    let _ = std::fs::remove_dir_all(&a);
    let _ = std::fs::remove_dir_all(&b);
}

#[test]
fn generated_files_are_recognized_by_the_parser() {
    use memcity_core::parse;
    let pe = parse(&memcity_fixtures::pe::build()).unwrap();
    let elf = parse(&memcity_fixtures::elf::build()).unwrap();
    assert_eq!(pe.functions.len(), memcity_fixtures::pe::FUNCTIONS.len());
    assert_eq!(elf.functions.len(), memcity_fixtures::elf::FUNCTIONS.len());
}
