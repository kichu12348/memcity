//! City_JSON: built once at startup, served verbatim (Req 13).
use bytes::Bytes;
use memcity_core::hexaddr;
use memcity_core::layout::Layout;
use memcity_core::{FunctionRecord, Section, StringRecord, Tier1Data};
use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CityJsonRef<'a> {
    sections: &'a [Section],
    functions: &'a [FunctionRecord],
    /// Functions found in the binary; greater than `functions.len()` when only the largest are shown.
    functions_total: usize,
    strings: &'a [StringRecord],
    strings_total: usize,
    warnings: u32,
    #[serde(serialize_with = "hexaddr::option::serialize")]
    entry_addr: Option<u64>,
    layout: &'a Layout,
    llm_available: bool,
}

/// Serializes Tier 1 data, the layout and `llmAvailable` into one compact JSON buffer.
pub fn build_city_json(
    tier1: &Tier1Data,
    layout: &Layout,
    llm_available: bool,
) -> Result<Bytes, serde_json::Error> {
    let city = CityJsonRef {
        sections: &tier1.sections,
        functions: &tier1.functions,
        functions_total: tier1.total_functions(),
        strings: &tier1.strings,
        strings_total: tier1.strings_total,
        warnings: tier1.warnings,
        entry_addr: tier1.entry_addr,
        layout,
        llm_available,
    };
    serde_json::to_vec(&city).map(Bytes::from)
}
