//! Parser: PE32+ / ELF64 x86-64 -> Tier1Data (no disassembly).
//!
//! `parse` detects the format, lets the format front end (`pe` / `elf`) produce sections and
//! function [`discovery::Candidate`]s, runs the shared [`discovery::discover`] pipeline, then adds
//! demangled names, per-function entropy (file-backed bytes only) and rodata strings.
//! Malformed or out-of-bounds items are skipped and counted in `Tier1Data::warnings`.
use crate::demangle::demangle;
use crate::entropy::entropy;
use crate::strings;
use crate::{FunctionRecord, FunctionRole, Section, SectionType, Tier1Data};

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

/// Most functions kept in Tier 1 (and so drawn). Larger binaries keep the biggest ones by size.
pub const MAX_FUNCTIONS: usize = 25_000;

/// Keeps the `MAX_FUNCTIONS` largest functions (ties: lower address first), always including the
/// entry point. Result stays in ascending address order. O(N log N).
fn cap_functions(mut found: Vec<discovery::Discovered>) -> Vec<discovery::Discovered> {
    if found.len() <= MAX_FUNCTIONS {
        return found;
    }
    let mut by_size: Vec<usize> = (0..found.len()).collect();
    by_size.sort_unstable_by_key(|&i| (std::cmp::Reverse(found[i].size), found[i].addr));
    let mut keep = vec![false; found.len()];
    for &i in by_size.iter().take(MAX_FUNCTIONS) {
        keep[i] = true;
    }
    if let Some(entry) = found.iter().position(|d| d.role == FunctionRole::Entry) {
        if !keep[entry] {
            keep[entry] = true;
            if let Some(&smallest) = by_size.get(MAX_FUNCTIONS - 1) {
                keep[smallest] = false;
            }
        }
    }
    let mut flags = keep.into_iter();
    found.retain(|_| flags.next().unwrap_or(false));
    found
}

fn finish(bytes: &[u8], raw: RawBinary) -> Tier1Data {
    let RawBinary { sections, candidates, entry_addr, warnings } = raw;
    let discovered = discovery::discover(&sections, &candidates);
    drop(candidates);
    let functions_total = discovered.len();
    // Cap first: demangling and entropy are only paid for functions that will be drawn.
    let discovered = cap_functions(discovered);

    let mut t1 = Tier1Data {
        sections,
        functions: Vec::with_capacity(discovered.len()),
        functions_total,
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

    // Entropy straight from the file buffer (no copies). `None` = no file-backed bytes.
    let entropies: Vec<Option<f64>> = t1
        .functions
        .iter()
        .map(|f| {
            let (off, len) = t1.function_file_range(f)?;
            let a = usize::try_from(off).ok()?;
            let b = usize::try_from(off.checked_add(len)?).ok()?;
            bytes.get(a..b).map(entropy)
        })
        .collect();
    for (f, e) in t1.functions.iter_mut().zip(entropies) {
        f.entropy = e.unwrap_or(0.0);
        // An unnamed function whose bytes are one repeated value is padding: a dead stub.
        if f.role == FunctionRole::Function
            && e == Some(0.0)
            && f.size > 0
            && f.raw_name == discovery::fallback_name(f.addr)
        {
            f.role = FunctionRole::Ruin;
        }
    }

    let mut collector = strings::Collector::new();
    for (idx, s) in t1.sections.iter().enumerate() {
        if s.section_type == SectionType::Rodata {
            collector.add_section(section_bytes(bytes, s), s.vaddr, idx);
        }
    }
    let (selected, total) = collector.finish();
    t1.strings_total = total;
    t1.strings = selected;
    t1
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::DiscoverySource;

    fn d(i: u64, size: u64, role: FunctionRole) -> discovery::Discovered {
        discovery::Discovered {
            addr: 0x1000 + i * 0x10,
            size,
            raw_name: format!("f{i}"),
            has_name: true,
            section_index: 0,
            role,
            source: DiscoverySource::Symbol,
        }
    }

    #[test]
    fn small_binaries_are_not_capped() {
        let v: Vec<_> = (0..MAX_FUNCTIONS as u64).map(|i| d(i, i + 1, FunctionRole::Function)).collect();
        assert_eq!(cap_functions(v.clone()), v);
    }

    #[test]
    fn huge_binaries_keep_the_largest_functions_and_the_entry_point() {
        let n = MAX_FUNCTIONS as u64 + 5_000;
        // Size grows with the index, so the smallest functions have the lowest indices.
        let mut v: Vec<_> = (0..n).map(|i| d(i, 100 + i, FunctionRole::Function)).collect();
        v[3].role = FunctionRole::Entry; // tiny, but must survive
        let kept = cap_functions(v);
        assert_eq!(kept.len(), MAX_FUNCTIONS);
        assert!(kept.windows(2).all(|w| w[0].addr < w[1].addr), "ascending by address");
        assert!(kept.iter().any(|f| f.role == FunctionRole::Entry));
        assert!(kept.iter().any(|f| f.size == 100 + n - 1), "the largest function is kept");
        // The 4,999 smallest non-entry functions are dropped (the entry took one slot).
        assert!(!kept.iter().any(|f| f.size == 100));
        let smallest_kept = kept.iter().filter(|f| f.role != FunctionRole::Entry).map(|f| f.size).min().unwrap();
        assert_eq!(smallest_kept, 100 + 5_001);
    }
}
