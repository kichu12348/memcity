//! Tier 1 data model. Serialized (camelCase, lowercase enums, hex addresses) into City_JSON.
use crate::hexaddr;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SectionType {
    Code,
    Rodata,
    Data,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SectionFlags {
    pub r: bool,
    pub w: bool,
    pub x: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Section {
    pub name: String,
    #[serde(with = "hexaddr")]
    pub vaddr: u64,
    #[serde(with = "hexaddr")]
    pub vsize: u64,
    #[serde(with = "hexaddr")]
    pub file_offset: u64,
    #[serde(with = "hexaddr")]
    pub file_size: u64,
    pub section_type: SectionType,
    pub flags: SectionFlags,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiscoverySource {
    Symbol,
    ExceptionTable,
    Export,
    Entry,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FunctionRole {
    Entry,
    Export,
    Ruin,
    Function,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FunctionRecord {
    #[serde(with = "hexaddr")]
    pub addr: u64,
    #[serde(with = "hexaddr")]
    pub size: u64,
    pub raw_name: String,
    pub demangled_name: String,
    pub section_index: usize,
    pub role: FunctionRole,
    /// Shannon entropy, bits/byte, 0.0..=8.0, rounded to 3 decimals.
    pub entropy: f64,
    pub source: DiscoverySource,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StringRecord {
    #[serde(with = "hexaddr")]
    pub addr: u64,
    pub section_index: usize,
    pub text: String,
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tier1Data {
    pub sections: Vec<Section>,
    /// Sorted ascending by address.
    pub functions: Vec<FunctionRecord>,
    /// Functions found in the binary. Greater than `functions.len()` when only the largest
    /// `parser::MAX_FUNCTIONS` are kept. `0` (old data) means "same as `functions.len()`".
    #[serde(default)]
    pub functions_total: usize,
    /// Sorted ascending by address, at most `strings::MAX_RECORDS` (the top meaningful, deduplicated strings).
    pub strings: Vec<StringRecord>,
    /// Total strings found (may exceed `strings.len()`).
    pub strings_total: usize,
    /// Count of skipped malformed / out-of-bounds entries.
    pub warnings: u32,
    #[serde(with = "hexaddr::option")]
    pub entry_addr: Option<u64>,
}

impl Tier1Data {
    /// Applies the city-wide role limits (one entry, ruins <= 8%, capped gates) to the records,
    /// so the roles in City_JSON match what the layout draws. Idempotent.
    pub fn apply_effective_roles(&mut self) {
        let roles = crate::roles::effective_roles(&self.functions, self.entry_addr);
        for (f, r) in self.functions.iter_mut().zip(roles) {
            f.role = r;
        }
    }

    /// Number of functions found in the binary (at least the number kept).
    pub fn total_functions(&self) -> usize {
        self.functions_total.max(self.functions.len())
    }

    /// File-backed byte range `(file_offset, len)` of a function, or `None` if it has zero file-backed bytes.
    /// `len` is clamped to what the containing section actually stores in the file.
    pub fn function_file_range(&self, f: &FunctionRecord) -> Option<(u64, u64)> {
        let sec = self.sections.get(f.section_index)?;
        let off_in_sec = f.addr.checked_sub(sec.vaddr)?;
        if off_in_sec >= sec.file_size {
            return None;
        }
        let len = f.size.min(sec.file_size - off_in_sec);
        if len == 0 {
            return None;
        }
        Some((sec.file_offset.checked_add(off_in_sec)?, len))
    }

    pub fn function_index_by_addr(&self, addr: u64) -> Option<usize> {
        self.functions.binary_search_by_key(&addr, |f| f.addr).ok()
    }
}
