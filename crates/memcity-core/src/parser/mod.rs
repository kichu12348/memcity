//! Parser: PE32+ / ELF64 x86-64 -> Tier1Data (no disassembly).
//!
//! `parse` detects the format, lets the format front end (`pe` / `elf`) produce sections and
//! function [`discovery::Candidate`]s, runs the shared [`discovery::discover`] pipeline, then adds
//! demangled names, per-function entropy (file-backed bytes only) and rodata strings.
//! Malformed or out-of-bounds items are skipped and counted in `Tier1Data::warnings`.
use crate::demangle::demangle;
use crate::entropy::entropy;
use crate::strings;
use crate::{FunctionRecord, Section, SectionType, Tier1Data};

pub mod discovery;
pub mod elf;
pub mod pe;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    /// Not PE32+ x86-64 / ELF64 x86-64. Message names the detected format or architecture.
    UnsupportedFormat(String),
    /// Structurally unusable input.
    Malformed(String),
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ParseError::UnsupportedFormat(m) => write!(f, "unsupported format: {m}"),
            ParseError::Malformed(m) => write!(f, "malformed input: {m}"),
        }
    }
}

impl std::error::Error for ParseError {}

/// Output of a format front end.
pub(crate) struct RawBinary {
    pub sections: Vec<Section>,
    pub candidates: Vec<discovery::Candidate>,
    pub entry_addr: Option<u64>,
    pub warnings: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Format {
    Pe,
    Elf,
}

const SUPPORTED: &str = "only PE32+ x86-64 and ELF64 x86-64 are supported";

fn le_u16(b: &[u8], off: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(off..off.checked_add(2)?)?.try_into().ok()?))
}

fn le_u32(b: &[u8], off: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(off..off.checked_add(4)?)?.try_into().ok()?))
}

fn elf_machine_name(m: u16) -> String {
    match m {
        3 => "x86".to_string(),
        8 => "MIPS".to_string(),
        20 => "PowerPC".to_string(),
        21 => "PowerPC64".to_string(),
        40 => "ARM".to_string(),
        62 => "x86-64".to_string(),
        183 => "AArch64".to_string(),
        243 => "RISC-V".to_string(),
        other => format!("machine {other}"),
    }
}

fn pe_machine_name(m: u16) -> String {
    match m {
        0x014c => "x86".to_string(),
        0x01c0 | 0x01c4 => "ARM".to_string(),
        0x8664 => "x86-64".to_string(),
        0xaa64 => "ARM64".to_string(),
        0x0200 => "IA-64".to_string(),
        other => format!("machine {other:#06x}"),
    }
}

fn detect(bytes: &[u8]) -> Result<Format, ParseError> {
    if bytes.len() < 4 {
        return Err(ParseError::Malformed(format!("file too short ({} bytes)", bytes.len())));
    }
    if bytes.starts_with(b"\x7fELF") {
        if bytes.len() < 64 {
            return Err(ParseError::Malformed("truncated ELF header".into()));
        }
        let class = bytes[4];
        let data = bytes[5];
        let machine = le_u16(bytes, 18).unwrap_or(0);
        let arch = elf_machine_name(if data == 2 { machine.swap_bytes() } else { machine });
        return match (class, data) {
            (2, 1) if machine == 62 => Ok(Format::Elf),
            (1, _) => Err(ParseError::UnsupportedFormat(format!(
                "ELF32 {arch} (32-bit); {SUPPORTED}"
            ))),
            (2, 2) => Err(ParseError::UnsupportedFormat(format!(
                "ELF64 {arch} big-endian; {SUPPORTED}"
            ))),
            (2, 1) => Err(ParseError::UnsupportedFormat(format!("ELF64 {arch}; {SUPPORTED}"))),
            _ => Err(ParseError::Malformed(format!(
                "invalid ELF identification (class {class}, data {data})"
            ))),
        };
    }
    if bytes.starts_with(b"MZ") {
        let lfanew = le_u32(bytes, 0x3c)
            .ok_or_else(|| ParseError::Malformed("truncated DOS header".into()))? as usize;
        let sig = bytes.get(lfanew..lfanew.saturating_add(4));
        match sig {
            Some(s) if s == b"PE\0\0" => {}
            Some(_) => {
                return Err(ParseError::UnsupportedFormat(format!(
                    "DOS/MZ executable without a PE header; {SUPPORTED}"
                )))
            }
            None => return Err(ParseError::Malformed("truncated PE header".into())),
        }
        let machine = le_u16(bytes, lfanew + 4)
            .ok_or_else(|| ParseError::Malformed("truncated COFF header".into()))?;
        let magic = le_u16(bytes, lfanew + 24)
            .ok_or_else(|| ParseError::Malformed("truncated PE optional header".into()))?;
        let arch = pe_machine_name(machine);
        return match magic {
            0x20b if machine == 0x8664 => Ok(Format::Pe),
            0x20b => Err(ParseError::UnsupportedFormat(format!("PE32+ {arch}; {SUPPORTED}"))),
            0x10b => Err(ParseError::UnsupportedFormat(format!(
                "PE32 {arch} (32-bit); {SUPPORTED}"
            ))),
            other => Err(ParseError::UnsupportedFormat(format!(
                "PE with optional header magic {other:#x}; {SUPPORTED}"
            ))),
        };
    }
    let m = &bytes[..4];
    Err(ParseError::UnsupportedFormat(format!(
        "unknown file format (magic {:02x} {:02x} {:02x} {:02x}); {SUPPORTED}",
        m[0], m[1], m[2], m[3]
    )))
}

/// File-backed bytes of a section (clamped to its virtual size). Empty when out of bounds.
pub(crate) fn section_bytes<'a>(file: &'a [u8], s: &Section) -> &'a [u8] {
    let len = s.file_size.min(s.vsize);
    let Some(end) = s.file_offset.checked_add(len) else {
        return &[];
    };
    let (Ok(a), Ok(b)) = (usize::try_from(s.file_offset), usize::try_from(end)) else {
        return &[];
    };
    file.get(a..b).unwrap_or(&[])
}

pub fn parse(bytes: &[u8]) -> Result<Tier1Data, ParseError> {
    let raw = match detect(bytes)? {
        Format::Pe => pe::parse(bytes)?,
        Format::Elf => elf::parse(bytes)?,
    };
    Ok(finish(bytes, raw))
}

fn finish(bytes: &[u8], raw: RawBinary) -> Tier1Data {
    let RawBinary { sections, candidates, entry_addr, warnings } = raw;
    let discovered = discovery::discover(&sections, &candidates);

    let mut t1 = Tier1Data {
        sections,
        functions: Vec::with_capacity(discovered.len()),
        strings: Vec::new(),
        strings_total: 0,
        warnings,
        entry_addr,
    };

    for d in discovered {
        let demangled_name = demangle(&d.raw_name);
        t1.functions.push(FunctionRecord {
            addr: d.addr,
            size: d.size,
            raw_name: d.raw_name,
            demangled_name,
            section_index: d.section_index,
            role: d.role,
            entropy: 0.0,
            source: d.source,
        });
    }

    let entropies: Vec<f64> = t1
        .functions
        .iter()
        .map(|f| match t1.function_file_range(f) {
            Some((off, len)) => {
                let a = usize::try_from(off).ok();
                let b = off.checked_add(len).and_then(|e| usize::try_from(e).ok());
                match (a, b) {
                    (Some(a), Some(b)) => bytes.get(a..b).map(entropy).unwrap_or(0.0),
                    _ => 0.0,
                }
            }
            None => 0.0,
        })
        .collect();
    for (f, e) in t1.functions.iter_mut().zip(entropies) {
        f.entropy = e;
    }

    let mut all = Vec::new();
    for (idx, s) in t1.sections.iter().enumerate() {
        if s.section_type == SectionType::Rodata {
            all.extend(strings::extract(section_bytes(bytes, s), s.vaddr, idx));
        }
    }
    let (selected, total) = strings::select(all);
    t1.strings_total = total;
    t1.strings = selected;
    t1
}
