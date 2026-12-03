//! Minimal valid PE32+ x86-64 executable, written byte by byte.
//!
//! Layout (ImageBase `0x1_4000_0000`):
//!
//! | section  | RVA    | raw offset | raw size | contents                                   |
//! |----------|--------|------------|----------|--------------------------------------------|
//! | `.text`  | 0x1000 | 0x400      | 0x800    | 7 functions (vsize 0x6E0)                  |
//! | `.rdata` | 0x2000 | 0xC00      | 0x200    | 2 strings, one UNWIND_INFO (vsize 0x34)    |
//! | `.edata` | 0x3000 | 0xE00      | 0x200    | export directory (1 export)                |
//! | `.pdata` | 0x4000 | 0x1000     | 0x200    | 5 RUNTIME_FUNCTION entries                 |
//!
//! A COFF symbol table (3 function symbols, no sizes) follows at file offset 0x1200.
//! See [`FUNCTIONS`] for the expected parser output.
use crate::code::*;
use crate::{ExpectedFn, ExpectedString};

pub const IMAGE_BASE: u64 = 0x1_4000_0000;
pub const TEXT_RVA: u64 = 0x1000;
pub const RDATA_RVA: u64 = 0x2000;
pub const EDATA_RVA: u64 = 0x3000;
pub const PDATA_RVA: u64 = 0x4000;

const TEXT_RAW: usize = 0x400;
const RDATA_RAW: usize = 0xC00;
const EDATA_RAW: usize = 0xE00;
const PDATA_RAW: usize = 0x1000;
const SYMTAB_RAW: usize = 0x1200;
const TEXT_VSIZE: u32 = 0x6E0;

pub const ENTRY_ADDR: u64 = IMAGE_BASE + 0x1000;
pub const MAIN_ADDR: u64 = IMAGE_BASE + 0x1020;
pub const RUST_ADDR: u64 = IMAGE_BASE + 0x1060;
pub const CPP_ADDR: u64 = IMAGE_BASE + 0x1080;
pub const EXPORT_ADDR: u64 = IMAGE_BASE + 0x10A0;
pub const RUIN_SMALL_ADDR: u64 = IMAGE_BASE + 0x10C0;
pub const RUIN_TALL_ADDR: u64 = IMAGE_BASE + 0x10E0;

pub const RUST_MANGLED: &str = "_ZN4core3fmt5write17h0123456789abcdefE";
pub const CPP_MANGLED: &str = "_ZN3foo3barEi";
pub const STRING_1: &str = "Hello, memcity!";
pub const STRING_2: &str = "fixture string two";
pub const STRING_1_ADDR: u64 = IMAGE_BASE + RDATA_RVA;
pub const STRING_2_ADDR: u64 = IMAGE_BASE + RDATA_RVA + 0x10;
const UNWIND_RVA: u64 = RDATA_RVA + 0x30;

/// Expected parser output, ascending by address.
///
/// * entry: no symbol, no `.pdata` -> source `entry`, size = distance to next start, fallback name.
/// * main / rust / cpp: COFF symbol (no size) + `.pdata` range -> source `symbol`, size from `.pdata`.
/// * exported_fn: only in the export table, no `.pdata` -> source `export`, size = distance to next start.
/// * ruins: only in `.pdata` -> source `exception_table`, fallback name. Unnamed alone is not a ruin (stripped\n/// binaries have no names); they are only dead stubs when <= 16 bytes or constant fill, so role `function`.
pub const FUNCTIONS: &[ExpectedFn] = &[
    ExpectedFn { addr: ENTRY_ADDR, size: 0x20, raw_name: "sub_140001000", demangled_name: "sub_140001000", role: "entry", source: "entry" },
    ExpectedFn { addr: MAIN_ADDR, size: 0x40, raw_name: "main", demangled_name: "main", role: "function", source: "symbol" },
    ExpectedFn { addr: RUST_ADDR, size: 0x20, raw_name: RUST_MANGLED, demangled_name: "core::fmt::write", role: "function", source: "symbol" },
    ExpectedFn { addr: CPP_ADDR, size: 0x20, raw_name: CPP_MANGLED, demangled_name: "foo::bar(int)", role: "function", source: "symbol" },
    ExpectedFn { addr: EXPORT_ADDR, size: 0x20, raw_name: "exported_fn", demangled_name: "exported_fn", role: "export", source: "export" },
    ExpectedFn { addr: RUIN_SMALL_ADDR, size: 0x20, raw_name: "sub_1400010c0", demangled_name: "sub_1400010c0", role: "function", source: "exception_table" },
    ExpectedFn { addr: RUIN_TALL_ADDR, size: 0x600, raw_name: "sub_1400010e0", demangled_name: "sub_1400010e0", role: "function", source: "exception_table" },
];

pub const STRINGS: &[ExpectedString] = &[
    ExpectedString { addr: STRING_1_ADDR, text: STRING_1 },
    ExpectedString { addr: STRING_2_ADDR, text: STRING_2 },
];

fn text_section() -> Vec<u8> {
    let mut t = Vec::new();
    t.extend(pe_entry_body(ENTRY_ADDR, MAIN_ADDR, 0x20));
    t.extend(main_body(MAIN_ADDR, STRING_1_ADDR, &[RUST_ADDR, CPP_ADDR, EXPORT_ADDR], 0x40));
    t.extend(ret_one(0x20));
    t.extend(lea_inc(0x20));
    t.extend(ret_42(0x20));
    t.extend(ret_zero(0x20));
    t.extend(noisy_body(0x600));
    assert_eq!(t.len(), TEXT_VSIZE as usize);
    t
}

fn rdata_section() -> Vec<u8> {
    let mut w = W::new();
    w.cstr(STRING_1).pad_to(0x10, 0);
    w.cstr(STRING_2).pad_to(0x30, 0);
    w.bytes(&[0x01, 0x00, 0x00, 0x00]); // UNWIND_INFO: version 1, no flags, no codes
    w.0
}

fn edata_section() -> Vec<u8> {
    let rva = |off: u32| (EDATA_RVA as u32) + off;
    let mut w = W::new();
    w.u32(0).u32(0).u16(0).u16(0); // characteristics, timestamp, version
    w.u32(rva(0x34)); // name rva
    w.u32(1).u32(1).u32(1); // ordinal base, #functions, #names
    w.u32(rva(0x28)).u32(rva(0x2C)).u32(rva(0x30)); // EAT, ENPT, EOT
    assert_eq!(w.len(), 0x28);
    w.u32((TEXT_RVA + 0xA0) as u32); // exported_fn
    w.u32(rva(0x40)); // name pointer
    w.u16(0).u16(0); // ordinal + pad
    assert_eq!(w.len(), 0x34);
    w.cstr("sample.exe").pad_to(0x40, 0);
    w.cstr("exported_fn");
    w.0
}

/// `.pdata` entries (begin, end, unwind) sorted by begin address. Entry stub and export are absent.
fn pdata_section() -> Vec<u8> {
    let entries: [(u64, u64); 5] = [
        (0x1020, 0x1060),
        (0x1060, 0x1080),
        (0x1080, 0x10A0),
        (0x10C0, 0x10E0),
        (0x10E0, 0x16E0),
    ];
    let mut w = W::new();
    for (b, e) in entries {
        w.u32(b as u32).u32(e as u32).u32(UNWIND_RVA as u32);
    }
    w.0
}

/// 3 COFF symbols (18 bytes each) + string table. Values are offsets inside `.text`.
fn symbols() -> (Vec<u8>, u32) {
    let mut strtab = W::new();
    strtab.u32(0); // size placeholder
    let rust_off = strtab.len() as u32;
    strtab.cstr(RUST_MANGLED);
    let cpp_off = strtab.len() as u32;
    strtab.cstr(CPP_MANGLED);
    let total = strtab.len() as u32;
    strtab.0[0..4].copy_from_slice(&total.to_le_bytes());

    let mut w = W::new();
    let sym = |w: &mut W, name: Result<&str, u32>, value: u32| {
        match name {
            Ok(n) => {
                w.name8(n);
            }
            Err(off) => {
                w.u32(0).u32(off);
            }
        }
        w.u32(value).u16(1).u16(0x20).u8(2).u8(0); // section 1, type FUNCTION, class EXTERNAL, no aux
    };
    sym(&mut w, Ok("main"), 0x20);
    sym(&mut w, Err(rust_off), 0x60);
    sym(&mut w, Err(cpp_off), 0x80);
    w.bytes(&strtab.0);
    (w.0, 3)
}

fn section_header(w: &mut W, name: &str, vsize: u32, rva: u64, raw_size: u32, raw_ptr: usize, chars: u32) {
    w.name8(name);
    w.u32(vsize).u32(rva as u32).u32(raw_size).u32(raw_ptr as u32);
    w.u32(0).u32(0).u16(0).u16(0).u32(chars);
}

pub fn build() -> Vec<u8> {
    let (sym_bytes, sym_count) = symbols();
    let mut f = W::new();

    // DOS header (64 bytes), e_lfanew = 0x40.
    f.bytes(b"MZ").pad_to(0x3C, 0).u32(0x40);
    // PE signature + COFF header.
    f.bytes(b"PE\0\0");
    f.u16(0x8664).u16(4).u32(0); // machine, #sections, timestamp
    f.u32(SYMTAB_RAW as u32).u32(sym_count); // symbol table
    f.u16(0xF0).u16(0x0022); // optional header size, EXECUTABLE_IMAGE | LARGE_ADDRESS_AWARE
    // Optional header (PE32+).
    f.u16(0x20B).u8(2).u8(0);
    f.u32(0x800).u32(0x600).u32(0); // sizes of code / initialized / uninitialized data
    f.u32(TEXT_RVA as u32).u32(TEXT_RVA as u32); // entry point, base of code
    f.u64(IMAGE_BASE).u32(0x1000).u32(0x200);
    f.u16(6).u16(0).u16(0).u16(0).u16(6).u16(0); // OS, image, subsystem versions
    f.u32(0).u32(0x5000).u32(0x400).u32(0); // win32 version, image size, headers size, checksum
    f.u16(3).u16(0x0160); // console subsystem, HIGH_ENTROPY_VA | DYNAMIC_BASE | NX_COMPAT
    f.u64(0x10_0000).u64(0x1000).u64(0x10_0000).u64(0x1000);
    f.u32(0).u32(16);
    // Data directories: [0] export, [3] exception.
    for i in 0..16 {
        match i {
            0 => f.u32(EDATA_RVA as u32).u32(0x4C),
            3 => f.u32(PDATA_RVA as u32).u32(5 * 12),
            _ => f.u32(0).u32(0),
        };
    }
    // Section table.
    section_header(&mut f, ".text", TEXT_VSIZE, TEXT_RVA, 0x800, TEXT_RAW, 0x6000_0020);
    section_header(&mut f, ".rdata", 0x34, RDATA_RVA, 0x200, RDATA_RAW, 0x4000_0040);
    section_header(&mut f, ".edata", 0x4C, EDATA_RVA, 0x200, EDATA_RAW, 0x4000_0040);
    section_header(&mut f, ".pdata", 5 * 12, PDATA_RVA, 0x200, PDATA_RAW, 0x4000_0040);
    f.pad_to(0x400, 0);

    f.bytes(&text_section()).pad_to(RDATA_RAW, 0);
    f.bytes(&rdata_section()).pad_to(EDATA_RAW, 0);
    f.bytes(&edata_section()).pad_to(PDATA_RAW, 0);
    f.bytes(&pdata_section()).pad_to(SYMTAB_RAW, 0);
    f.bytes(&sym_bytes);
    f.0
}
