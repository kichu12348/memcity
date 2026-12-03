//! Parser tests on the committed PE/ELF fixtures (tasks 4.4) plus malformed-input behavior.
use memcity_core::{parse, DiscoverySource, FunctionRole, ParseError, SectionType, Tier1Data};
use memcity_fixtures::{elf, pe, ExpectedFn, ExpectedString};
use std::path::PathBuf;

fn fixture_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures").join(name)
}

fn load(name: &str) -> Vec<u8> {
    std::fs::read(fixture_path(name)).unwrap_or_else(|e| panic!("read fixture {name}: {e}"))
}

fn role_str(r: FunctionRole) -> &'static str {
    match r {
        FunctionRole::Entry => "entry",
        FunctionRole::Export => "export",
        FunctionRole::Ruin => "ruin",
        FunctionRole::Function => "function",
    }
}

fn source_str(s: DiscoverySource) -> &'static str {
    match s {
        DiscoverySource::Symbol => "symbol",
        DiscoverySource::ExceptionTable => "exception_table",
        DiscoverySource::Export => "export",
        DiscoverySource::Entry => "entry",
    }
}

fn assert_functions(t1: &Tier1Data, expected: &[ExpectedFn]) {
    assert_eq!(t1.functions.len(), expected.len(), "function count: {:#?}", t1.functions);
    for (f, e) in t1.functions.iter().zip(expected) {
        assert_eq!(f.addr, e.addr, "addr of {}", e.raw_name);
        assert_eq!(f.size, e.size, "size of {}", e.raw_name);
        assert_eq!(f.raw_name, e.raw_name, "raw name at {:#x}", e.addr);
        assert_eq!(f.demangled_name, e.demangled_name, "demangled name at {:#x}", e.addr);
        assert_eq!(role_str(f.role), e.role, "role of {}", e.raw_name);
        assert_eq!(source_str(f.source), e.source, "source of {}", e.raw_name);
        let sec = &t1.sections[f.section_index];
        assert!(sec.flags.x, "function must be in an executable section");
        assert!(f.addr >= sec.vaddr && f.addr + f.size <= sec.vaddr + sec.vsize);
        assert!((0.0..=8.0).contains(&f.entropy));
    }
}

fn assert_strings(t1: &Tier1Data, expected: &[ExpectedString]) {
    assert_eq!(t1.strings.len(), expected.len(), "strings: {:#?}", t1.strings);
    assert_eq!(t1.strings_total, expected.len());
    for (s, e) in t1.strings.iter().zip(expected) {
        assert_eq!(s.addr, e.addr);
        assert_eq!(s.text, e.text);
        assert!(!s.truncated);
        assert_eq!(t1.sections[s.section_index].section_type, SectionType::Rodata);
    }
}

fn entropy_of(t1: &Tier1Data, file: &[u8], addr: u64) -> f64 {
    let f = &t1.functions[t1.function_index_by_addr(addr).expect("function")];
    let (off, len) = t1.function_file_range(f).expect("file-backed bytes");
    memcity_core::entropy::entropy(&file[off as usize..(off + len) as usize])
}

// ---------------------------------------------------------------------------------------------
// PE

#[test]
fn pe_fixture_functions_strings_and_sections() {
    let bytes = load("sample.exe");
    let t1 = parse(&bytes).expect("parse sample.exe");
    assert_eq!(t1.warnings, 0);
    assert_eq!(t1.entry_addr, Some(pe::ENTRY_ADDR));
    assert_functions(&t1, pe::FUNCTIONS);
    assert_strings(&t1, pe::STRINGS);

    let names: Vec<_> = t1.sections.iter().map(|s| (s.name.as_str(), s.section_type)).collect();
    assert_eq!(
        names,
        vec![
            (".text", SectionType::Code),
            (".rdata", SectionType::Rodata),
            (".edata", SectionType::Other),
            (".pdata", SectionType::Other),
        ]
    );
    let text = &t1.sections[0];
    assert_eq!(text.vaddr, pe::IMAGE_BASE + 0x1000);
    assert_eq!(text.vsize, 0x6E0);
    assert_eq!(text.file_offset, 0x400);
    assert_eq!(text.file_size, 0x800);
    assert!(text.flags.x && text.flags.r && !text.flags.w);
}

#[test]
fn pe_fixture_entropy_and_roles() {
    let bytes = load("sample.exe");
    let t1 = parse(&bytes).unwrap();
    let tall = &t1.functions[t1.function_index_by_addr(pe::RUIN_TALL_ADDR).unwrap()];
    assert!(tall.entropy > 7.0, "noisy function entropy {}", tall.entropy);
    assert_eq!(tall.entropy, entropy_of(&t1, &bytes, pe::RUIN_TALL_ADDR));
    let small = &t1.functions[t1.function_index_by_addr(pe::RUIN_SMALL_ADDR).unwrap()];
    assert!(small.entropy > 0.0 && small.entropy < 3.0);
    assert!(t1.functions.iter().any(|f| f.role == FunctionRole::Export));
    assert!(t1.functions.iter().any(|f| f.role == FunctionRole::Entry));
}

#[test]
fn pe_fixture_has_real_call_between_functions() {
    // main (0x...1020) calls the Rust function at +0x60: find an E8 rel32 whose target is RUST_ADDR.
    let bytes = load("sample.exe");
    let main_off = 0x400 + 0x20;
    let body = &bytes[main_off..main_off + 0x40];
    let mut found = false;
    for i in 0..body.len() - 4 {
        if body[i] == 0xE8 {
            let rel = i32::from_le_bytes(body[i + 1..i + 5].try_into().unwrap());
            let target = (pe::MAIN_ADDR + i as u64 + 5).wrapping_add(rel as i64 as u64);
            if target == pe::RUST_ADDR {
                found = true;
            }
        }
    }
    assert!(found, "no call main -> rust fn");
}

#[test]
fn pe_without_symbol_table_still_discovers_functions() {
    let mut bytes = load("sample.exe");
    // COFF header at 0x44: PointerToSymbolTable at +8, NumberOfSymbols at +12.
    bytes[0x4C..0x54].fill(0);
    let t1 = parse(&bytes).expect("parse");
    // main / rust / cpp are now pdata-only functions with fallback names (unnamed is not a ruin).
    let main = &t1.functions[t1.function_index_by_addr(pe::MAIN_ADDR).unwrap()];
    assert_eq!(main.raw_name, "sub_140001020");
    assert_eq!(main.role, FunctionRole::Function);
    assert_eq!(main.source, DiscoverySource::ExceptionTable);
    assert_eq!(main.size, 0x40);
    assert_eq!(t1.functions.len(), pe::FUNCTIONS.len());
}

// ---------------------------------------------------------------------------------------------
// ELF

#[test]
fn elf_fixture_functions_strings_and_sections() {
    let bytes = load("sample.elf");
    let t1 = parse(&bytes).expect("parse sample.elf");
    assert_eq!(t1.warnings, 0);
    assert_eq!(t1.entry_addr, Some(elf::START_ADDR));
    assert_functions(&t1, elf::FUNCTIONS);
    assert_strings(&t1, elf::STRINGS);

    let names: Vec<_> = t1.sections.iter().map(|s| (s.name.as_str(), s.section_type)).collect();
    assert_eq!(
        names,
        vec![
            (".text", SectionType::Code),
            (".rodata", SectionType::Rodata),
            (".eh_frame", SectionType::Other),
            (".symtab", SectionType::Other),
            (".strtab", SectionType::Other),
            (".shstrtab", SectionType::Other),
        ]
    );
    assert_eq!(t1.sections[0].vaddr, 0x40_1000);
    assert_eq!(t1.sections[0].file_offset, 0x1000);
    assert_eq!(t1.sections[0].vsize, 0x6C0);
}

#[test]
fn elf_fixture_entropy() {
    let bytes = load("sample.elf");
    let t1 = parse(&bytes).unwrap();
    let tall = &t1.functions[t1.function_index_by_addr(elf::RUIN_TALL_ADDR).unwrap()];
    assert!(tall.entropy > 7.0);
    assert_eq!(tall.entropy, entropy_of(&t1, &bytes, elf::RUIN_TALL_ADDR));
}

#[test]
fn elf_without_symbol_table_still_discovers_functions() {
    let mut bytes = load("sample.elf");
    let shoff = u64::from_le_bytes(bytes[0x28..0x30].try_into().unwrap()) as usize;
    let symtab_hdr = shoff + 4 * 64; // section index 4
    bytes[symtab_hdr + 4..symtab_hdr + 8].copy_from_slice(&0u32.to_le_bytes()); // sh_type = SHT_NULL
    let t1 = parse(&bytes).expect("parse");
    // `_start` is now reported only through the entry point; FDEs cover the rest.
    let start = &t1.functions[t1.function_index_by_addr(elf::START_ADDR).unwrap()];
    assert_eq!(start.role, FunctionRole::Entry);
    assert_eq!(start.source, DiscoverySource::Entry);
    assert_eq!(start.raw_name, "sub_401000");
    let main = &t1.functions[t1.function_index_by_addr(elf::MAIN_ADDR).unwrap()];
    assert_eq!(main.role, FunctionRole::Function);
    assert_eq!(main.source, DiscoverySource::ExceptionTable);
    assert_eq!(t1.functions.len(), elf::FUNCTIONS.len());
}

// ---------------------------------------------------------------------------------------------
// Unsupported / malformed input

fn assert_unsupported(bytes: &[u8], needle: &str) {
    match parse(bytes) {
        Err(ParseError::UnsupportedFormat(m)) => {
            assert!(m.contains(needle), "message {m:?} should contain {needle:?}")
        }
        other => panic!("expected UnsupportedFormat containing {needle:?}, got {other:?}"),
    }
}

#[test]
fn garbage_and_tiny_inputs_are_errors() {
    assert!(matches!(parse(&[]), Err(ParseError::Malformed(_))));
    assert!(matches!(parse(&[1, 2, 3]), Err(ParseError::Malformed(_))));
    assert_unsupported(b"this is definitely not a binary", "unknown file format");
    assert_unsupported(&[0u8; 4096], "unknown file format");
    assert_unsupported(b"\xCF\xFA\xED\xFE\x07\x00\x00\x01 mach-o", "unknown file format");
}

#[test]
fn truncated_headers_are_errors() {
    let elf = load("sample.elf");
    let exe = load("sample.exe");
    assert!(parse(&elf[..30]).is_err());
    assert!(parse(&elf[..63]).is_err());
    assert!(parse(&exe[..2]).is_err());
    assert!(parse(&exe[..0x30]).is_err());
    assert!(parse(&exe[..0x50]).is_err());
}

#[test]
fn elf32_is_rejected_naming_the_format() {
    let mut b = load("sample.elf");
    b[4] = 1; // ELFCLASS32
    assert_unsupported(&b, "ELF32");
}

#[test]
fn elf_other_architectures_are_rejected_naming_the_arch() {
    let mut b = load("sample.elf");
    b[18..20].copy_from_slice(&40u16.to_le_bytes());
    assert_unsupported(&b, "ARM");
    b[18..20].copy_from_slice(&183u16.to_le_bytes());
    assert_unsupported(&b, "AArch64");
    b[18..20].copy_from_slice(&3u16.to_le_bytes());
    assert_unsupported(&b, "x86");
}

#[test]
fn elf_big_endian_is_rejected() {
    let mut b = load("sample.elf");
    b[5] = 2;
    assert_unsupported(&b, "big-endian");
}

#[test]
fn pe32_is_rejected_naming_the_format() {
    let mut b = load("sample.exe");
    b[0x58..0x5A].copy_from_slice(&0x10Bu16.to_le_bytes());
    b[0x44..0x46].copy_from_slice(&0x014Cu16.to_le_bytes());
    assert_unsupported(&b, "PE32 x86 (32-bit)");
}

#[test]
fn pe_arm64_is_rejected_naming_the_arch() {
    let mut b = load("sample.exe");
    b[0x44..0x46].copy_from_slice(&0xAA64u16.to_le_bytes());
    assert_unsupported(&b, "ARM64");
}

#[test]
fn dos_only_executable_is_rejected() {
    let mut b = vec![0u8; 0x100];
    b[0] = b'M';
    b[1] = b'Z';
    b[0x3C] = 0x80;
    assert_unsupported(&b, "DOS/MZ");
}

#[test]
fn out_of_bounds_sections_are_skipped_with_warnings() {
    // Cut the file in the middle of .rdata/.edata: later sections lie outside the file.
    let exe = load("sample.exe");
    let t1 = parse(&exe[..0xC80]).expect("truncated PE with intact headers still parses");
    assert!(t1.warnings > 0);
    assert!(t1.sections.len() < 4);
    assert!(t1.sections.iter().any(|s| s.name == ".text"));

    // ELF cut inside .rodata: section headers are gone entirely.
    let elf = load("sample.elf");
    assert!(parse(&elf[..0x2010]).is_err());
}

#[test]
fn corrupted_section_offset_is_a_warning_not_an_error() {
    let mut elf = load("sample.elf");
    let shoff = u64::from_le_bytes(elf[0x28..0x30].try_into().unwrap()) as usize;
    // .rodata (index 2): sh_offset = 0xFFFF_0000
    let h = shoff + 2 * 64;
    elf[h + 24..h + 32].copy_from_slice(&0xFFFF_0000u64.to_le_bytes());
    let t1 = parse(&elf).expect("parse");
    assert!(t1.warnings >= 1);
    assert!(t1.sections.iter().all(|s| s.name != ".rodata"));
    assert!(t1.strings.is_empty());
    assert!(!t1.functions.is_empty());
}

#[test]
fn every_prefix_and_random_mutations_never_panic() {
    let files = [load("sample.exe"), load("sample.elf")];
    for f in &files {
        // Every prefix length (step keeps the test fast but still hits all header offsets).
        for n in (0..f.len()).step_by(7) {
            let _ = parse(&f[..n]);
        }
        for n in 0..0x200.min(f.len()) {
            let _ = parse(&f[..n]);
        }
        // Deterministic byte mutations.
        let mut x: u64 = 0x1234_5678_9ABC_DEF1;
        for _ in 0..1500 {
            let mut g = f.clone();
            for _ in 0..4 {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                let pos = (x as usize) % g.len();
                g[pos] = (x >> 40) as u8;
            }
            if let Ok(t1) = parse(&g) {
                assert!(t1.functions.windows(2).all(|w| w[0].addr < w[1].addr));
                assert!(t1.strings.windows(2).all(|w| w[0].addr <= w[1].addr));
            }
        }
    }
}

#[test]
fn committed_fixtures_match_generator_output() {
    assert_eq!(load("sample.exe"), pe::build());
    assert_eq!(load("sample.elf"), elf::build());
}
