//! A synthetic 20,000-function Tier1Data builds City_JSON and is served without panic (Req 7.1).
mod common;

use common::*;
use memcity_core::layout::layout;
use memcity_core::{
    DiscoverySource, FunctionRecord, FunctionRole, Section, SectionFlags, SectionType, StringRecord, Tier1Data,
};
use memcity_server::{AppState, LlmConfig};

const N: usize = 20_000;

fn big_tier1() -> Tier1Data {
    // Sizes cycle through every bucket and include a few stacked towers (>= 262144) and ruins.
    let sizes: [u64; 9] = [10, 100, 500, 2_000, 8_000, 30_000, 70_000, 300_000, 700_000];
    let mut functions = Vec::with_capacity(N);
    let mut addr = 0x1000u64;
    for i in 0..N {
        let size = if i % 997 == 0 { sizes[7 + (i / 997) % 2] } else { sizes[i % 7] };
        let role = match i {
            0 => FunctionRole::Entry,
            1..=20 => FunctionRole::Export,
            _ if i % 5 == 0 => FunctionRole::Ruin,
            _ => FunctionRole::Function,
        };
        let name = if role == FunctionRole::Ruin { format!("sub_{addr:x}") } else { format!("fn_{i}") };
        functions.push(FunctionRecord {
            addr,
            size,
            raw_name: name.clone(),
            demangled_name: name,
            section_index: 0,
            role,
            entropy: ((i % 8001) as f64) / 1000.0,
            source: DiscoverySource::Symbol,
        });
        addr += size.next_multiple_of(16);
    }
    let text_size = addr - 0x1000;
    let strings: Vec<StringRecord> = (0..500)
        .map(|i| StringRecord {
            addr: 0x4000_0000 + i * 32,
            section_index: 1,
            text: format!("string number {i}"),
            truncated: false,
        })
        .collect();
    Tier1Data {
        sections: vec![
            Section {
                name: ".text".into(),
                vaddr: 0x1000,
                vsize: text_size,
                file_offset: 0x400,
                file_size: text_size,
                section_type: SectionType::Code,
                flags: SectionFlags { r: true, w: false, x: true },
            },
            Section {
                name: ".rodata".into(),
                vaddr: 0x4000_0000,
                vsize: 0x10000,
                file_offset: 0x400 + text_size,
                file_size: 0x10000,
                section_type: SectionType::Rodata,
                flags: SectionFlags { r: true, w: false, x: false },
            },
        ],
        functions_total: N,
        functions,
        strings_total: 500,
        strings,
        warnings: 3,
        entry_addr: Some(0x1000),
    }
}

#[tokio::test]
async fn twenty_thousand_functions_build_and_serve() {
    let t1 = big_tier1();
    assert_eq!(t1.functions.len(), N);
    let (buildings, props) = memcity_server::server::embedded_manifests().expect("manifests");
    let lay = layout(&t1, &buildings, &props);

    let dir = tempfile::tempdir().unwrap();
    let state = AppState::with_layout(t1, &lay, dir.path().join("none.bin"), LlmConfig::disabled())
        .expect("City_JSON builds for 20,000 functions");
    assert!(state.city_json().len() > 1_000_000, "sanity: city is big ({} bytes)", state.city_json().len());

    let addr = start(state).await;
    let resp = http().get(format!("http://{addr}/api/city")).send().await.unwrap();
    assert_eq!(resp.status().as_u16(), 200);
    let v: serde_json::Value = resp.json().await.unwrap();
    assert_eq!(v["functions"].as_array().unwrap().len(), N);
    assert_eq!(v["strings"].as_array().unwrap().len(), 500);
    assert_eq!(v["stringsTotal"], 500);
    assert_eq!(v["warnings"], 3);

    // Every function is placed exactly once, either as a single building or as a stack.
    let placed_buildings = v["layout"]["buildings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|b| b["funcIndex"].is_u64())
        .count();
    let stacks = v["layout"]["stacks"].as_array().unwrap().len();
    assert_eq!(placed_buildings + stacks, N);
    assert!(stacks >= 1, "some functions are >= 262144 bytes");
}
