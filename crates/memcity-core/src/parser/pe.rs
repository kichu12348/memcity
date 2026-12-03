//! PE32+ x86-64 front end: sections, COFF symbols (when present), `.pdata` runtime functions,
//! export table and entry point -> [`RawBinary`].
//!
//! All addresses are full virtual addresses (`ImageBase + RVA`). COFF symbol values are accepted
//! either as an offset inside their section (PE specification) or as an RVA.
use super::discovery::Candidate;
use super::{le_u32, ParseError, RawBinary};
use crate::{DiscoverySource, Section, SectionFlags, SectionType};
use goblin::options::ParseMode;
use goblin::pe::options::ParseOptions;
use goblin::pe::section_table::SectionTable;
use goblin::pe::PE;

const MEM_EXECUTE: u32 = 0x2000_0000;
const MEM_READ: u32 = 0x4000_0000;
const MEM_WRITE: u32 = 0x8000_0000;

const RUNTIME_FUNCTION_SIZE: usize = 12;
const COFF_SYMBOL_SIZE: usize = 18;

fn section_type(name: &str, ch: u32) -> SectionType {
    if ch & MEM_EXECUTE != 0 {
        SectionType::Code
    } else if name.starts_with(".rdata") || name.starts_with(".rodata") {
        SectionType::Rodata
    } else if ch & MEM_WRITE != 0 {
        SectionType::Data
    } else {
        SectionType::Other
    }
}

fn nul_terminated(b: &[u8]) -> String {
    let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    String::from_utf8_lossy(&b[..end]).into_owned()
}

/// Map an RVA to a file offset using the raw section headers.
fn rva_to_offset(sections: &[SectionTable], file_len: usize, rva: u64) -> Option<usize> {
    for s in sections {
        let va = u64::from(s.virtual_address);
        let raw = u64::from(s.size_of_raw_data);
        let span = raw.max(u64::from(s.virtual_size));
        if rva >= va && rva < va.saturating_add(span) {
            let delta = rva - va;
            if delta >= raw {
                return None;
            }
            let off = u64::from(s.pointer_to_raw_data).checked_add(delta)?;
            let off = usize::try_from(off).ok()?;
            return (off < file_len).then_some(off);
        }
    }
    None
}

pub(crate) fn parse(bytes: &[u8]) -> Result<RawBinary, ParseError> {
    let mut opts = ParseOptions::default();
    opts.parse_mode = ParseMode::Permissive;
    opts.parse_imports = false;
    opts.parse_tls_data = false;
    opts.parse_resources = false;
    opts.parse_attribute_certificates = false;
    let pe = PE::parse_with_opts(bytes, &opts)
        .map_err(|e| ParseError::Malformed(format!("PE: {e}")))?;
    let optional = pe
        .header
        .optional_header
        .ok_or_else(|| ParseError::Malformed("PE: missing optional header".into()))?;
    let image_base = pe.image_base;
    let mut warnings: u32 = 0;
    let file_len = bytes.len();

    // Sections.
    let mut sections: Vec<Section> = Vec::new();
    for st in &pe.sections {
        let name = match &st.real_name {
            Some(n) => n.clone(),
            None => nul_terminated(&st.name),
        };
        let raw_off = u64::from(st.pointer_to_raw_data);
        let raw_size = u64::from(st.size_of_raw_data);
        if raw_size > 0 && raw_off.saturating_add(raw_size) > file_len as u64 {
            warnings += 1;
            continue;
        }
        let ch = st.characteristics;
        let vsize = if st.virtual_size == 0 { raw_size } else { u64::from(st.virtual_size) };
        sections.push(Section {
            name: name.clone(),
            vaddr: image_base.wrapping_add(u64::from(st.virtual_address)),
            vsize,
            file_offset: if raw_size == 0 { 0 } else { raw_off },
            file_size: raw_size,
            section_type: section_type(&name, ch),
            flags: SectionFlags {
                r: ch & MEM_READ != 0,
                w: ch & MEM_WRITE != 0,
                x: ch & MEM_EXECUTE != 0,
            },
        });
    }

    let mut candidates: Vec<Candidate> = Vec::new();

    // Entry point.
    let mut entry_addr = None;
    if pe.entry != 0 {
        let a = image_base.wrapping_add(u64::from(pe.entry));
        entry_addr = Some(a);
        let mut c = Candidate::new(a, DiscoverySource::Entry);
        c.is_entry = true;
        candidates.push(c);
    }

    // Exports (forwarders are not code in this image).
    for e in &pe.exports {
        if e.reexport.is_some() {
            continue;
        }
        if e.rva == 0 {
            warnings += 1;
            continue;
        }
        let mut c = Candidate::new(image_base.wrapping_add(e.rva as u64), DiscoverySource::Export);
        c.is_export = true;
        c.name = e.name.map(str::to_string).filter(|n| !n.is_empty());
        candidates.push(c);
    }

    // .pdata runtime function table.
    if let Some(dir) = optional.data_directories.get_exception_table() {
        if dir.virtual_address != 0 && dir.size != 0 {
            match rva_to_offset(&pe.sections, file_len, u64::from(dir.virtual_address)) {
                None => warnings += 1,
                Some(off) => {
                    let wanted = dir.size as usize;
                    let avail = wanted.min(file_len - off);
                    if avail < wanted || avail % RUNTIME_FUNCTION_SIZE != 0 {
                        warnings += 1;
                    }
                    for k in 0..avail / RUNTIME_FUNCTION_SIZE {
                        let o = off + k * RUNTIME_FUNCTION_SIZE;
                        let (Some(begin), Some(end)) = (le_u32(bytes, o), le_u32(bytes, o + 4)) else {
                            warnings += 1;
                            continue;
                        };
                        if begin == 0 && end == 0 {
                            continue; // padding
                        }
                        if end <= begin {
                            warnings += 1;
                            continue;
                        }
                        let mut c = Candidate::new(
                            image_base.wrapping_add(u64::from(begin)),
                            DiscoverySource::ExceptionTable,
                        );
                        c.range_size = Some(u64::from(end - begin));
                        candidates.push(c);
                    }
                }
            }
        }
    }

    // COFF symbol table (usually absent in images).
    let coff = &pe.header.coff_header;
    let sym_off = coff.pointer_to_symbol_table as usize;
    let sym_count = coff.number_of_symbol_table as usize;
    if sym_off != 0 && sym_count != 0 {
        parse_coff_symbols(bytes, &pe.sections, image_base, sym_off, sym_count, &mut candidates, &mut warnings);
    }

    Ok(RawBinary { sections, candidates, entry_addr, warnings })
}

fn parse_coff_symbols(
    bytes: &[u8],
    sections: &[SectionTable],
    image_base: u64,
    sym_off: usize,
    sym_count: usize,
    candidates: &mut Vec<Candidate>,
    warnings: &mut u32,
) {
    let file_len = bytes.len();
    if sym_off >= file_len {
        *warnings += 1;
        return;
    }
    let strtab_start = sym_count
        .checked_mul(COFF_SYMBOL_SIZE)
        .and_then(|n| n.checked_add(sym_off));
    let mut count = sym_count;
    if strtab_start.map_or(true, |s| s > file_len) {
        *warnings += 1;
        count = (file_len - sym_off) / COFF_SYMBOL_SIZE;
    }
    let strtab_start = strtab_start.filter(|&s| s <= file_len);

    let mut i = 0usize;
    while i < count {
        let o = sym_off + i * COFF_SYMBOL_SIZE;
        let Some(rec) = bytes.get(o..o + COFF_SYMBOL_SIZE) else {
            *warnings += 1;
            break;
        };
        let naux = rec[17] as usize;
        let step = 1 + naux;
        let class = rec[16];
        let typ = u16::from_le_bytes([rec[14], rec[15]]);
        let sec_num = i16::from_le_bytes([rec[12], rec[13]]);
        let value = u64::from(u32::from_le_bytes([rec[8], rec[9], rec[10], rec[11]]));
        i += step;

        if sec_num <= 0 || sec_num as usize > sections.len() {
            continue;
        }
        let sec = &sections[sec_num as usize - 1];
        let is_func_type = (typ >> 4) == 2;
        let is_exec = sec.characteristics & MEM_EXECUTE != 0;
        let wanted = (is_func_type && (class == 2 || class == 3)) || (class == 2 && is_exec);
        if !wanted || !is_exec {
            continue;
        }

        // Name: inline (8 bytes) or `\0\0\0\0` + string-table offset.
        let name = if rec[0..4] == [0, 0, 0, 0] {
            let off = u32::from_le_bytes([rec[4], rec[5], rec[6], rec[7]]) as usize;
            let s = strtab_start.and_then(|s| s.checked_add(off)).filter(|&p| p < file_len);
            match s {
                Some(p) => nul_terminated(&bytes[p..]),
                None => {
                    *warnings += 1;
                    continue;
                }
            }
        } else {
            nul_terminated(&rec[0..8])
        };
        if name.is_empty() {
            continue;
        }

        let va = u64::from(sec.virtual_address);
        let span = u64::from(sec.virtual_size.max(sec.size_of_raw_data));
        let rva = if value < span {
            va + value
        } else if value >= va && value < va + span {
            value
        } else {
            *warnings += 1;
            continue;
        };
        let mut c = Candidate::new(image_base.wrapping_add(rva), DiscoverySource::Symbol);
        c.name = Some(name);
        candidates.push(c);
    }
}
