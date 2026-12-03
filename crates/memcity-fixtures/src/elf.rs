//! Minimal valid ELF64 x86-64 `ET_EXEC`, written byte by byte.
//!
//! | section      | vaddr    | file offset | contents                                   |
//! |--------------|----------|-------------|--------------------------------------------|
//! | `.text`      | 0x401000 | 0x1000      | 6 functions (size 0x6C0)                   |
//! | `.rodata`    | 0x402000 | 0x2000      | 2 strings (size 0x23)                      |
//! | `.eh_frame`  | 0x402040 | 0x2040      | 1 CIE + 5 FDEs + terminator (size 0x94)    |
//! | `.symtab`    |          | 0x2100      | 6 symbols (1 undefined)                    |
//! | `.strtab`    |          |             |                                            |
//! | `.shstrtab`  |          |             |                                            |
//!
//! See [`FUNCTIONS`] for the expected parser output.
use crate::code::*;
use crate::{ExpectedFn, ExpectedString};

pub const TEXT_ADDR: u64 = 0x40_1000;
pub const RODATA_ADDR: u64 = 0x40_2000;
pub const EH_FRAME_ADDR: u64 = 0x40_2040;

pub const START_ADDR: u64 = TEXT_ADDR;
pub const MAIN_ADDR: u64 = TEXT_ADDR + 0x20;
pub const RUST_ADDR: u64 = TEXT_ADDR + 0x60;
pub const CPP_ADDR: u64 = TEXT_ADDR + 0x80;
pub const RUIN_SMALL_ADDR: u64 = TEXT_ADDR + 0xA0;
pub const RUIN_TALL_ADDR: u64 = TEXT_ADDR + 0xC0;

pub const RUST_MANGLED: &str = "_ZN4core3fmt5write17h0123456789abcdefE";
pub const CPP_MANGLED: &str = "_Z3addii";
pub const STRING_1: &str = "Hello, memcity!";
pub const STRING_2: &str = "fixture string two";
pub const STRING_1_ADDR: u64 = RODATA_ADDR;
pub const STRING_2_ADDR: u64 = RODATA_ADDR + 0x10;

const TEXT_SIZE: usize = 0x6C0;
const RODATA_SIZE: usize = 0x23;
const TEXT_OFF: usize = 0x1000;
const RODATA_OFF: usize = 0x2000;
const EH_FRAME_OFF: usize = 0x2040;
const SYMTAB_OFF: usize = 0x2100;

/// Expected parser output, ascending by address.
///
/// * `_start`, main, rust: symbol with size.
/// * cpp: symbol with size 0, so the size (0x20) comes from the `.eh_frame` FDE.
/// * ruins: only in `.eh_frame` -> source `exception_table`, fallback name. Unnamed alone is not a ruin (stripped\n/// binaries have no names); they are only dead stubs when <= 16 bytes or constant fill, so role `function`.
pub const FUNCTIONS: &[ExpectedFn] = &[
    ExpectedFn { addr: START_ADDR, size: 0x20, raw_name: "_start", demangled_name: "_start", role: "entry", source: "symbol" },
    ExpectedFn { addr: MAIN_ADDR, size: 0x40, raw_name: "main", demangled_name: "main", role: "function", source: "symbol" },
    ExpectedFn { addr: RUST_ADDR, size: 0x20, raw_name: RUST_MANGLED, demangled_name: "core::fmt::write", role: "function", source: "symbol" },
    ExpectedFn { addr: CPP_ADDR, size: 0x20, raw_name: CPP_MANGLED, demangled_name: "add(int, int)", role: "function", source: "symbol" },
    ExpectedFn { addr: RUIN_SMALL_ADDR, size: 0x20, raw_name: "sub_4010a0", demangled_name: "sub_4010a0", role: "function", source: "exception_table" },
    ExpectedFn { addr: RUIN_TALL_ADDR, size: 0x600, raw_name: "sub_4010c0", demangled_name: "sub_4010c0", role: "function", source: "exception_table" },
];

pub const STRINGS: &[ExpectedString] = &[
    ExpectedString { addr: STRING_1_ADDR, text: STRING_1 },
    ExpectedString { addr: STRING_2_ADDR, text: STRING_2 },
];

fn text_section() -> Vec<u8> {
    let mut t = Vec::new();
    t.extend(elf_start_body(START_ADDR, MAIN_ADDR, 0x20));
    t.extend(main_body(MAIN_ADDR, STRING_1_ADDR, &[RUST_ADDR, CPP_ADDR], 0x40));
    t.extend(ret_one(0x20));
    t.extend(lea_inc(0x20));
    t.extend(ret_zero(0x20));
    t.extend(noisy_body(0x600));
    assert_eq!(t.len(), TEXT_SIZE);
    t
}

fn rodata_section() -> Vec<u8> {
    let mut w = W::new();
    w.cstr(STRING_1).pad_to(0x10, 0);
    w.cstr(STRING_2);
    assert_eq!(w.len(), RODATA_SIZE);
    w.0
}

/// One CIE (augmentation `zR`, pcrel|sdata4) and one FDE per listed `(start, size)`.
fn eh_frame_section(fdes: &[(u64, u32)]) -> Vec<u8> {
    let mut w = W::new();
    // CIE: length 20.
    w.u32(20).u32(0).u8(1).bytes(b"zR\0");
    w.u8(1).u8(0x78).u8(16); // code align 1, data align -8, return address register 16
    w.u8(1).u8(0x1B); // augmentation length 1, FDE encoding pcrel|sdata4
    w.bytes(&[0x0C, 0x07, 0x08, 0x90, 0x01]); // def_cfa r7+8; offset r16 at cfa-8
    w.pad_to(24, 0);
    for &(start, size) in fdes {
        let pos = w.len();
        w.u32(20);
        w.u32((pos + 4) as u32); // distance from this field back to the CIE at offset 0
        let field = EH_FRAME_ADDR + w.len() as u64;
        w.i32((start as i64 - field as i64) as i32); // pcrel
        w.u32(size);
        w.u8(0); // augmentation length
        w.pad_to(pos + 24, 0);
    }
    w.u32(0); // terminator
    w.0
}

fn push_sym(w: &mut W, name: u32, info: u8, shndx: u16, value: u64, size: u64) {
    w.u32(name).u8(info).u8(0).u16(shndx).u64(value).u64(size);
}

#[allow(clippy::too_many_arguments)]
fn push_shdr(w: &mut W, name: u32, ty: u32, flags: u64, addr: u64, off: u64, size: u64, link: u32, info: u32, align: u64, entsize: u64) {
    w.u32(name).u32(ty).u64(flags).u64(addr).u64(off).u64(size);
    w.u32(link).u32(info).u64(align).u64(entsize);
}

pub fn build() -> Vec<u8> {
    let eh = eh_frame_section(&[
        (MAIN_ADDR, 0x40),
        (RUST_ADDR, 0x20),
        (CPP_ADDR, 0x20),
        (RUIN_SMALL_ADDR, 0x20),
        (RUIN_TALL_ADDR, 0x600),
    ]);
    assert_eq!(eh.len(), 0x94);

    // String tables.
    let mut strtab = W::new();
    strtab.u8(0);
    let mut name_of = |s: &str| {
        let o = strtab.len() as u32;
        strtab.cstr(s);
        o
    };
    let n_puts = name_of("puts");
    let n_start = name_of("_start");
    let n_main = name_of("main");
    let n_rust = name_of(RUST_MANGLED);
    let n_cpp = name_of(CPP_MANGLED);

    let mut shstr = W::new();
    shstr.u8(0);
    let mut sh_name = |s: &str| {
        let o = shstr.len() as u32;
        shstr.cstr(s);
        o
    };
    let sn_text = sh_name(".text");
    let sn_rodata = sh_name(".rodata");
    let sn_eh = sh_name(".eh_frame");
    let sn_symtab = sh_name(".symtab");
    let sn_strtab = sh_name(".strtab");
    let sn_shstrtab = sh_name(".shstrtab");

    // Symbols: null, undefined `puts`, then global functions in .text (section 1).
    const FUNC_GLOBAL: u8 = 0x12;
    let mut symtab = W::new();
    push_sym(&mut symtab, 0, 0, 0, 0, 0);
    push_sym(&mut symtab, n_puts, FUNC_GLOBAL, 0, 0, 0);
    push_sym(&mut symtab, n_start, FUNC_GLOBAL, 1, START_ADDR, 0x20);
    push_sym(&mut symtab, n_main, FUNC_GLOBAL, 1, MAIN_ADDR, 0x40);
    push_sym(&mut symtab, n_rust, FUNC_GLOBAL, 1, RUST_ADDR, 0x20);
    push_sym(&mut symtab, n_cpp, FUNC_GLOBAL, 1, CPP_ADDR, 0); // size unknown -> FDE range

    let strtab_off = SYMTAB_OFF + symtab.len();
    let shstr_off = strtab_off + strtab.len();
    let shdr_off = (shstr_off + shstr.len() + 7) & !7;

    let mut f = W::new();
    // ELF header.
    f.bytes(&[0x7F, b'E', b'L', b'F', 2, 1, 1, 0]).pad_to(16, 0);
    f.u16(2).u16(62).u32(1); // ET_EXEC, EM_X86_64, EV_CURRENT
    f.u64(START_ADDR).u64(0x40).u64(shdr_off as u64);
    f.u32(0).u16(64).u16(56).u16(3).u16(64).u16(7).u16(6);
    // Program headers.
    let phdr = |f: &mut W, flags: u32, off: u64, vaddr: u64, size: u64| {
        f.u32(1).u32(flags).u64(off).u64(vaddr).u64(vaddr).u64(size).u64(size).u64(0x1000);
    };
    phdr(&mut f, 4, 0, 0x40_0000, 0xE8);
    phdr(&mut f, 5, TEXT_OFF as u64, TEXT_ADDR, TEXT_SIZE as u64);
    phdr(&mut f, 4, RODATA_OFF as u64, RODATA_ADDR, (EH_FRAME_OFF - RODATA_OFF + eh.len()) as u64);
    assert_eq!(f.len(), 0xE8);

    f.pad_to(TEXT_OFF, 0).bytes(&text_section());
    f.pad_to(RODATA_OFF, 0).bytes(&rodata_section());
    f.pad_to(EH_FRAME_OFF, 0).bytes(&eh);
    f.pad_to(SYMTAB_OFF, 0).bytes(&symtab.0);
    f.bytes(&strtab.0).bytes(&shstr.0);
    f.pad_to(shdr_off, 0);

    // Section headers.
    push_shdr(&mut f, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0);
    push_shdr(&mut f, sn_text, 1, 0x6, TEXT_ADDR, TEXT_OFF as u64, TEXT_SIZE as u64, 0, 0, 16, 0);
    push_shdr(&mut f, sn_rodata, 1, 0x2, RODATA_ADDR, RODATA_OFF as u64, RODATA_SIZE as u64, 0, 0, 16, 0);
    push_shdr(&mut f, sn_eh, 1, 0x2, EH_FRAME_ADDR, EH_FRAME_OFF as u64, eh.len() as u64, 0, 0, 8, 0);
    push_shdr(&mut f, sn_symtab, 2, 0, 0, SYMTAB_OFF as u64, symtab.len() as u64, 5, 1, 8, 24);
    push_shdr(&mut f, sn_strtab, 3, 0, 0, strtab_off as u64, strtab.len() as u64, 0, 0, 1, 0);
    push_shdr(&mut f, sn_shstrtab, 3, 0, 0, shstr_off as u64, shstr.len() as u64, 0, 0, 1, 0);
    f.0
}
