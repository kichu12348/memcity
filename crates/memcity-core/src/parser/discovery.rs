//! Format-independent function discovery.
//!
//! Pure function over candidate function starts. The PE and ELF front ends only produce
//! [`Candidate`]s; everything else (deduplication, section filtering, sizing, roles, fallback names)
//! happens here so it can be property-tested without any binary.
use crate::{DiscoverySource, FunctionRole, Section};

/// One candidate function start reported by a single source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub addr: u64,
    pub source: DiscoverySource,
    /// Symbol or export name. Empty names are treated as `None`.
    pub name: Option<String>,
    /// Size from a symbol table entry. Zero means "unknown".
    pub symbol_size: Option<u64>,
    /// Size from an exception-table range (`.pdata` / `.eh_frame` FDE). Zero means "unknown".
    pub range_size: Option<u64>,
    pub is_export: bool,
    pub is_entry: bool,
}

impl Candidate {
    pub fn new(addr: u64, source: DiscoverySource) -> Self {
        Candidate {
            addr,
            source,
            name: None,
            symbol_size: None,
            range_size: None,
            is_export: false,
            is_entry: false,
        }
    }
}

/// A function after discovery, before demangling and entropy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Discovered {
    pub addr: u64,
    pub size: u64,
    /// Chosen raw name; the fallback name `sub_<hex>` when there is no symbol or export name.
    pub raw_name: String,
    /// Whether `raw_name` came from a real symbol/export name (not the fallback).
    pub has_name: bool,
    pub section_index: usize,
    pub role: FunctionRole,
    pub source: DiscoverySource,
}

/// Source priority, lower is higher priority: symbol > exception table > export > entry.
/// (Export and entry share priority class 3 in the design; export wins ties here.)
pub fn source_rank(s: DiscoverySource) -> u8 {
    match s {
        DiscoverySource::Symbol => 0,
        DiscoverySource::ExceptionTable => 1,
        DiscoverySource::Export => 2,
        DiscoverySource::Entry => 3,
    }
}

/// Role precedence: entry > export > ruin (unnamed dead stub) > function.
///
/// A missing name alone does not make a ruin: stripped binaries have no names at all, and their
/// functions are ordinary buildings. Only unnamed functions of at most `RUIN_STUB_MAX_BYTES` bytes
/// (including zero-size ones) are dead stubs. `parse` also marks unnamed, constant-fill regions
/// (entropy 0) as ruins once their entropy is known.
pub fn classify_role(is_entry: bool, is_export: bool, has_name: bool, size: u64) -> FunctionRole {
    if is_entry {
        FunctionRole::Entry
    } else if is_export {
        FunctionRole::Export
    } else if !has_name && size <= crate::roles::RUIN_STUB_MAX_BYTES {
        FunctionRole::Ruin
    } else {
        FunctionRole::Function
    }
}

/// `sub_<lowercase hex address>`.
pub fn fallback_name(addr: u64) -> String {
    format!("sub_{addr:x}")
}

/// End (exclusive) of a section in virtual address space.
pub fn section_end(s: &Section) -> u64 {
    s.vaddr.saturating_add(s.vsize)
}

/// Index of the first executable section containing `addr`.
pub fn executable_section_of(sections: &[Section], addr: u64) -> Option<usize> {
    sections
        .iter()
        .position(|s| s.flags.x && addr >= s.vaddr && addr < section_end(s))
}

/// Merge candidates into function records sorted by ascending address.
///
/// * One record per distinct address. The name comes from the highest-priority candidate that has
///   a non-empty name (ties: first in input order); the source is that of the highest-priority
///   candidate (by [`source_rank`]).
/// * Starts outside every executable section are dropped.
/// * Size: first non-zero symbol size (in priority order), else first non-zero exception range,
///   else the distance to the next start in the same section (or to the section end), then
///   clamped so `addr + size <= section end`.
/// * Role: see [`classify_role`], with entry/export flags OR-ed across candidates at an address.
pub fn discover(sections: &[Section], candidates: &[Candidate]) -> Vec<Discovered> {
    // Stable sort keeps input order within (addr, rank).
    let mut order: Vec<usize> = (0..candidates.len()).collect();
    order.sort_by_key(|&i| (candidates[i].addr, source_rank(candidates[i].source)));

    struct Merged {
        addr: u64,
        section_index: usize,
        source: DiscoverySource,
        name: Option<String>,
        symbol_size: u64,
        range_size: u64,
        is_export: bool,
        is_entry: bool,
    }

    let mut merged: Vec<Merged> = Vec::new();
    let mut i = 0;
    while i < order.len() {
        let addr = candidates[order[i]].addr;
        let mut j = i;
        while j < order.len() && candidates[order[j]].addr == addr {
            j += 1;
        }
        if let Some(section_index) = executable_section_of(sections, addr) {
            let group = &order[i..j];
            let mut m = Merged {
                addr,
                section_index,
                source: candidates[group[0]].source,
                name: None,
                symbol_size: 0,
                range_size: 0,
                is_export: false,
                is_entry: false,
            };
            for &gi in group {
                let c = &candidates[gi];
                if m.name.is_none() {
                    if let Some(n) = c.name.as_ref().filter(|n| !n.is_empty()) {
                        m.name = Some(n.clone());
                    }
                }
                if m.symbol_size == 0 {
                    m.symbol_size = c.symbol_size.unwrap_or(0);
                }
                if m.range_size == 0 {
                    m.range_size = c.range_size.unwrap_or(0);
                }
                m.is_export |= c.is_export;
                m.is_entry |= c.is_entry;
            }
            merged.push(m);
        }
        i = j;
    }

    // `merged` is ascending by address. Sizes: walk backwards tracking the next start per section.
    let mut next_start: Vec<Option<u64>> = vec![None; sections.len()];
    let mut out: Vec<Discovered> = Vec::with_capacity(merged.len());
    for m in merged.iter().rev() {
        let sec = &sections[m.section_index];
        let end = section_end(sec);
        let mut size = if m.symbol_size != 0 {
            m.symbol_size
        } else if m.range_size != 0 {
            m.range_size
        } else {
            next_start[m.section_index].unwrap_or(end).saturating_sub(m.addr)
        };
        size = size.min(end - m.addr);
        next_start[m.section_index] = Some(m.addr);
        let has_name = m.name.is_some();
        out.push(Discovered {
            addr: m.addr,
            size,
            raw_name: m.name.clone().unwrap_or_else(|| fallback_name(m.addr)),
            has_name,
            section_index: m.section_index,
            role: classify_role(m.is_entry, m.is_export, has_name, size),
            source: m.source,
        });
    }
    out.reverse();
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{SectionFlags, SectionType};

    fn text(vaddr: u64, vsize: u64) -> Section {
        Section {
            name: ".text".into(),
            vaddr,
            vsize,
            file_offset: 0,
            file_size: vsize,
            section_type: SectionType::Code,
            flags: SectionFlags { r: true, w: false, x: true },
        }
    }

    #[test]
    fn dedup_and_sizes() {
        let secs = vec![text(0x1000, 0x100)];
        let mut a = Candidate::new(0x1000, DiscoverySource::Entry);
        a.is_entry = true;
        let mut b = Candidate::new(0x1000, DiscoverySource::Symbol);
        b.name = Some("start".into());
        let c = Candidate::new(0x1040, DiscoverySource::ExceptionTable);
        let mut d = Candidate::new(0x1080, DiscoverySource::ExceptionTable);
        d.range_size = Some(0x1000);
        let outside = Candidate::new(0x5000, DiscoverySource::Symbol);
        let r = discover(&secs, &[d, a, c, b, outside]);
        assert_eq!(r.len(), 3);
        assert_eq!((r[0].addr, r[0].size, r[0].role, r[0].source), (0x1000, 0x40, FunctionRole::Entry, DiscoverySource::Symbol));
        assert_eq!(r[0].raw_name, "start");
        assert_eq!((r[1].addr, r[1].size, r[1].role), (0x1040, 0x40, FunctionRole::Function));
        assert_eq!(r[1].raw_name, "sub_1040");
        assert_eq!(r[2].size, 0x80); // clamped to section end
    }
}
