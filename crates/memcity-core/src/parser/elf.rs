//! ELF64 x86-64 (little-endian) front end: sections, `.symtab` / `.dynsym` function symbols,
//! `.eh_frame` FDE ranges and the entry point -> [`RawBinary`].
//!
//! Uses goblin for the header, section headers, string tables and symbol tables, each parsed in
//! isolation so one broken table only costs a warning. `.eh_frame` is decoded here (goblin has no
//! FDE parser).
use super::discovery::Candidate;
use super::{ParseError, RawBinary};
use crate::{DiscoverySource, Section, SectionFlags, SectionType};
use goblin::container::{Container, Ctx, Endian};
use goblin::elf::{Elf, SectionHeader, Symtab};
use goblin::strtab::Strtab;
use std::collections::BTreeMap;

const SHT_NULL: u32 = 0;
const SHT_SYMTAB: u32 = 2;
const SHT_NOBITS: u32 = 8;
const SHT_DYNSYM: u32 = 11;
const SHF_WRITE: u64 = 1;
const SHF_ALLOC: u64 = 2;
const SHF_EXECINSTR: u64 = 4;
const STT_FUNC: u8 = 2;
const STT_GNU_IFUNC: u8 = 10;
const STB_GLOBAL: u8 = 1;
const STB_WEAK: u8 = 2;
const SYM_SIZE: usize = 24;

fn section_type(name: &str, flags: u64) -> SectionType {
    if flags & SHF_EXECINSTR != 0 {
        SectionType::Code
    } else if name.starts_with(".rodata") || name.starts_with(".rdata") {
        SectionType::Rodata
    } else if flags & SHF_ALLOC != 0 && flags & SHF_WRITE != 0 {
        SectionType::Data
    } else {
        SectionType::Other
    }
}

/// `(offset, size)` of a section's file bytes if they lie inside the file.
fn file_range(sh: &SectionHeader, file_len: usize) -> Option<(usize, usize)> {
    let off = usize::try_from(sh.sh_offset).ok()?;
    let size = usize::try_from(sh.sh_size).ok()?;
    let end = off.checked_add(size)?;
    (end <= file_len).then_some((off, size))
}

pub(crate) fn parse(bytes: &[u8]) -> Result<RawBinary, ParseError> {
    let header = Elf::parse_header(bytes).map_err(|e| ParseError::Malformed(format!("ELF: {e}")))?;
    let ctx = Ctx::new(Container::Big, Endian::Little);
    let file_len = bytes.len();
    let mut warnings: u32 = 0;

    // Section headers.
    let mut shnum = header.e_shnum as usize;
    let shoff = usize::try_from(header.e_shoff).unwrap_or(usize::MAX);
    if shoff != 0 && shnum == 0 {
        // Extended section count lives in sh_size of header 0.
        if let Ok(first) = SectionHeader::parse(bytes, shoff, 1, ctx) {
            shnum = usize::try_from(first.first().map_or(0, |s| s.sh_size)).unwrap_or(0);
        }
    }
    let mut headers: Vec<SectionHeader> = Vec::new();
    if shoff != 0 && shnum != 0 {
        let table_end = shnum.checked_mul(64).and_then(|n| n.checked_add(shoff));
        match table_end {
            Some(e) if e <= file_len => match SectionHeader::parse(bytes, shoff, shnum, ctx) {
                Ok(h) => headers = h,
                Err(_) => warnings += 1,
            },
            _ => warnings += 1,
        }
    }

    // Section name string table.
    let shstr = headers
        .get(header.e_shstrndx as usize)
        .and_then(|sh| file_range(sh, file_len))
        .and_then(|(off, size)| Strtab::parse(bytes, off, size, 0).ok());

    let mut sections: Vec<Section> = Vec::new();
    // Index of the output section for each header index (for eh_frame lookup).
    let mut eh_frames: Vec<usize> = Vec::new();
    for (i, sh) in headers.iter().enumerate() {
        if sh.sh_type == SHT_NULL {
            continue;
        }
        let name = shstr
            .as_ref()
            .and_then(|s| s.get_at(sh.sh_name))
            .unwrap_or("")
            .to_string();
        let nobits = sh.sh_type == SHT_NOBITS;
        if !nobits && sh.sh_size > 0 && file_range(sh, file_len).is_none() {
            warnings += 1;
            continue;
        }
        if name == ".eh_frame" && !nobits {
            eh_frames.push(i);
        }
        sections.push(Section {
            vaddr: sh.sh_addr,
            vsize: sh.sh_size,
            file_offset: if nobits || sh.sh_size == 0 { 0 } else { sh.sh_offset },
            file_size: if nobits { 0 } else { sh.sh_size },
            section_type: section_type(&name, sh.sh_flags),
            flags: SectionFlags {
                r: sh.sh_flags & SHF_ALLOC != 0,
                w: sh.sh_flags & SHF_WRITE != 0,
                x: sh.sh_flags & SHF_EXECINSTR != 0,
            },
            name,
        });
    }

    let mut candidates: Vec<Candidate> = Vec::new();

    // Entry point.
    let mut entry_addr = None;
    if header.e_entry != 0 {
        entry_addr = Some(header.e_entry);
        let mut c = Candidate::new(header.e_entry, DiscoverySource::Entry);
        c.is_entry = true;
        candidates.push(c);
    }

    // Symbol tables.
    for sh in &headers {
        if sh.sh_type != SHT_SYMTAB && sh.sh_type != SHT_DYNSYM {
            continue;
        }
        let dynamic = sh.sh_type == SHT_DYNSYM;
        let Some((off, size)) = file_range(sh, file_len) else {
            warnings += 1;
            continue;
        };
        let strtab = headers
            .get(sh.sh_link as usize)
            .and_then(|l| file_range(l, file_len))
            .and_then(|(o, s)| Strtab::parse(bytes, o, s, 0).ok());
        let Some(strtab) = strtab else {
            warnings += 1;
            continue;
        };
        let count = size / SYM_SIZE;
        let symtab = match Symtab::parse(bytes, off, count, ctx) {
            Ok(s) => s,
            Err(_) => {
                warnings += 1;
                continue;
            }
        };
        for sym in symtab.iter() {
            let ty = sym.st_type();
            if ty != STT_FUNC && ty != STT_GNU_IFUNC {
                continue;
            }
            if sym.st_shndx == 0 || sym.st_shndx >= 0xff00 || sym.st_value == 0 {
                continue;
            }
            let name = match strtab.get_at(sym.st_name) {
                Some(n) => n.to_string(),
                None => {
                    warnings += 1;
                    continue;
                }
            };
            if dynamic {
                let bind = sym.st_bind();
                if bind != STB_GLOBAL && bind != STB_WEAK {
                    continue;
                }
            }
            let mut c = Candidate::new(
                sym.st_value,
                if dynamic { DiscoverySource::Export } else { DiscoverySource::Symbol },
            );
            c.name = Some(name).filter(|n| !n.is_empty());
            c.symbol_size = Some(sym.st_size);
            c.is_export = dynamic;
            candidates.push(c);
        }
    }

    // .eh_frame FDEs.
    for &i in &eh_frames {
        let Some(sh) = headers.get(i) else { continue };
        let Some((off, size)) = file_range(sh, file_len) else { continue };
        parse_eh_frame(&bytes[off..off + size], sh.sh_addr, &mut candidates, &mut warnings);
    }

    if sections.is_empty() {
        return Err(ParseError::Malformed("ELF: no usable section headers".into()));
    }
    Ok(RawBinary { sections, candidates, entry_addr, warnings })
}

// ---------------------------------------------------------------------------------------------
// .eh_frame

fn rd_u16(d: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_le_bytes(d.get(o..o.checked_add(2)?)?.try_into().ok()?))
}
fn rd_u32(d: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(d.get(o..o.checked_add(4)?)?.try_into().ok()?))
}
fn rd_u64(d: &[u8], o: usize) -> Option<u64> {
    Some(u64::from_le_bytes(d.get(o..o.checked_add(8)?)?.try_into().ok()?))
}

fn uleb(d: &[u8], o: &mut usize) -> Option<u64> {
    let mut result = 0u64;
    let mut shift = 0u32;
    loop {
        let b = *d.get(*o)?;
        *o += 1;
        if shift < 64 {
            result |= u64::from(b & 0x7f) << shift;
        }
        shift += 7;
        if b & 0x80 == 0 {
            return Some(result);
        }
        if shift > 70 {
            return None;
        }
    }
}

fn sleb(d: &[u8], o: &mut usize) -> Option<i64> {
    let mut result = 0i64;
    let mut shift = 0u32;
    loop {
        let b = *d.get(*o)?;
        *o += 1;
        if shift < 64 {
            result |= i64::from(b & 0x7f) << shift;
        }
        shift += 7;
        if b & 0x80 == 0 {
            if shift < 64 && b & 0x40 != 0 {
                result |= -1i64 << shift;
            }
            return Some(result);
        }
        if shift > 70 {
            return None;
        }
    }
}

/// Size in bytes of a fixed-size pointer encoding, or `None` for unsupported / variable encodings.
fn enc_size(enc: u8) -> Option<usize> {
    match enc & 0x0f {
        0x00 | 0x04 | 0x0c => Some(8),
        0x02 | 0x0a => Some(2),
        0x03 | 0x0b => Some(4),
        _ => None,
    }
}

/// Decode an encoded value as a signed number (raw, before applying the application bits).
fn enc_value(d: &[u8], o: usize, enc: u8) -> Option<i64> {
    match enc & 0x0f {
        0x00 | 0x04 => rd_u64(d, o).map(|v| v as i64),
        0x0c => rd_u64(d, o).map(|v| v as i64),
        0x02 => rd_u16(d, o).map(i64::from),
        0x0a => rd_u16(d, o).map(|v| i64::from(v as i16)),
        0x03 => rd_u32(d, o).map(i64::from),
        0x0b => rd_u32(d, o).map(|v| i64::from(v as i32)),
        _ => None,
    }
}

/// Length of the entry at `pos`: `(header_len, body_len)`; `None` on truncation. `Some((_, 0))` for terminator.
fn entry_len(d: &[u8], pos: usize) -> Option<(usize, usize)> {
    let l = rd_u32(d, pos)?;
    if l == 0xffff_ffff {
        let l64 = rd_u64(d, pos + 4)?;
        Some((12, usize::try_from(l64).ok()?))
    } else {
        Some((4, l as usize))
    }
}

/// FDE pointer encoding declared by the CIE at `cie_pos` (default `DW_EH_PE_absptr`).
fn cie_fde_encoding(d: &[u8], cie_pos: usize) -> Option<u8> {
    let (hdr, body_len) = entry_len(d, cie_pos)?;
    let body = cie_pos.checked_add(hdr)?;
    let end = body.checked_add(body_len)?;
    if end > d.len() || rd_u32(d, body)? != 0 {
        return None;
    }
    let mut o = body + 4;
    let version = *d.get(o)?;
    o += 1;
    if version != 1 && version != 3 {
        return None;
    }
    let aug_start = o;
    while *d.get(o)? != 0 {
        o += 1;
    }
    let aug = &d[aug_start..o];
    o += 1;
    uleb(d, &mut o)?; // code alignment
    sleb(d, &mut o)?; // data alignment
    if version == 1 {
        o += 1; // return address register
    } else {
        uleb(d, &mut o)?;
    }
    let mut enc = 0x00u8;
    if aug.first() == Some(&b'z') {
        let alen = uleb(d, &mut o)? as usize;
        let aend = o.checked_add(alen)?;
        if aend > end {
            return None;
        }
        for &c in &aug[1..] {
            match c {
                b'R' => {
                    enc = *d.get(o)?;
                    o += 1;
                }
                b'L' => o += 1,
                b'P' => {
                    let penc = *d.get(o)?;
                    o += 1;
                    o += enc_size(penc)?;
                }
                b'S' | b'B' => {}
                _ => break,
            }
        }
    }
    Some(enc)
}

fn parse_eh_frame(d: &[u8], sec_vaddr: u64, out: &mut Vec<Candidate>, warnings: &mut u32) {
    let mut cies: BTreeMap<usize, Option<u8>> = BTreeMap::new();
    let mut pos = 0usize;
    while pos + 4 <= d.len() {
        let Some((hdr, body_len)) = entry_len(d, pos) else {
            *warnings += 1;
            return;
        };
        if hdr == 4 && body_len == 0 {
            return; // terminator
        }
        let body = pos + hdr;
        let Some(end) = body.checked_add(body_len).filter(|&e| e <= d.len()) else {
            *warnings += 1;
            return;
        };
        let Some(id) = rd_u32(d, body) else {
            *warnings += 1;
            pos = end;
            continue;
        };
        if id != 0 {
            // FDE: `id` is the distance from this field back to the CIE.
            let cie_pos = body.checked_sub(id as usize);
            let enc = cie_pos.and_then(|cp| *cies.entry(cp).or_insert_with(|| cie_fde_encoding(d, cp)));
            let field = body + 4;
            let parsed = enc.and_then(|enc| {
                let sz = enc_size(enc)?;
                if enc & 0x70 != 0 && enc & 0x70 != 0x10 {
                    return None;
                }
                let raw = enc_value(d, field, enc)?;
                let range = enc_value(d, field + sz, enc & 0x0f)?;
                let start = if enc & 0x70 == 0x10 {
                    (sec_vaddr.wrapping_add(field as u64) as i64).wrapping_add(raw) as u64
                } else {
                    raw as u64
                };
                (range > 0 && field + 2 * sz <= end).then_some((start, range as u64))
            });
            match parsed {
                Some((start, range)) => {
                    let mut c = Candidate::new(start, DiscoverySource::ExceptionTable);
                    c.range_size = Some(range);
                    out.push(c);
                }
                None => *warnings += 1,
            }
        }
        pos = end;
    }
}
