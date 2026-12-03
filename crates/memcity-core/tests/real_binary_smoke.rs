//! Parse this test executable itself (a real, multi-megabyte Rust binary on Windows/Linux).
//! Checks invariants only; skipped when the host format is unsupported (e.g. Mach-O).
use memcity_core::{parse, ParseError};

#[test]
fn parses_own_test_executable() {
    let exe = std::env::current_exe().expect("current_exe");
    let bytes = std::fs::read(&exe).expect("read test exe");
    let t1 = match parse(&bytes) {
        Ok(t) => t,
        Err(ParseError::UnsupportedFormat(_)) => return,
        Err(e) => panic!("real binary failed to parse: {e}"),
    };
    assert!(!t1.sections.is_empty());
    assert!(!t1.functions.is_empty(), "a real Rust binary has thousands of functions");
    assert!(t1.functions.windows(2).all(|w| w[0].addr < w[1].addr));
    assert!(t1.strings.windows(2).all(|w| w[0].addr <= w[1].addr));
    assert!(t1.strings.len() <= memcity_core::strings::MAX_RECORDS && t1.strings_total >= t1.strings.len());
    assert!(t1.functions.len() <= memcity_core::parser::MAX_FUNCTIONS && t1.total_functions() >= t1.functions.len());
    for f in &t1.functions {
        let s = &t1.sections[f.section_index];
        assert!(s.flags.x);
        assert!(f.addr + f.size <= s.vaddr + s.vsize);
        assert!(!f.demangled_name.is_empty());
        assert!((0.0..=8.0).contains(&f.entropy));
    }
    eprintln!(
        "real binary: {} sections, {} functions, {}/{} strings, {} warnings",
        t1.sections.len(),
        t1.functions.len(),
        t1.strings.len(),
        t1.strings_total,
        t1.warnings
    );
}
