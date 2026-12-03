// Feature: memcity, Property 1: Start-address deduplication keeps highest-priority source
use memcity_core::parser::discovery::{classify_role, discover, fallback_name, source_rank, Candidate};
use memcity_core::{DiscoverySource, Section, SectionFlags, SectionType};
use proptest::prelude::*;
use std::collections::BTreeSet;

fn exec_section() -> Section {
    Section {
        name: ".text".into(),
        vaddr: 0x1000,
        vsize: 0x400,
        file_offset: 0,
        file_size: 0x400,
        section_type: SectionType::Code,
        flags: SectionFlags { r: true, w: false, x: true },
    }
}

fn source() -> impl Strategy<Value = DiscoverySource> {
    prop_oneof![
        Just(DiscoverySource::Symbol),
        Just(DiscoverySource::ExceptionTable),
        Just(DiscoverySource::Export),
        Just(DiscoverySource::Entry),
    ]
}

fn candidate() -> impl Strategy<Value = Candidate> {
    (
        // Few distinct addresses so duplicates are common; some outside the section.
        prop_oneof![0x0F00u64..0x0F10, 0x1000u64..0x1010, 0x1400u64..0x1410],
        source(),
        proptest::option::of("[a-z]{1,6}"),
        proptest::option::of(0u64..0x40),
        proptest::option::of(0u64..0x40),
        any::<bool>(),
        any::<bool>(),
    )
        .prop_map(|(addr, source, name, symbol_size, range_size, is_export, is_entry)| Candidate {
            addr,
            source,
            name,
            symbol_size,
            range_size,
            is_export,
            is_entry,
        })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]

    #[test]
    fn one_record_per_address_with_highest_priority_name_and_source(
        cands in proptest::collection::vec(candidate(), 0..40)
    ) {
        let secs = vec![exec_section()];
        let out = discover(&secs, &cands);

        let inside = |a: u64| (0x1000..0x1400).contains(&a);
        let addrs: BTreeSet<u64> = cands.iter().map(|c| c.addr).filter(|&a| inside(a)).collect();
        prop_assert_eq!(out.iter().map(|d| d.addr).collect::<Vec<_>>(), addrs.iter().copied().collect::<Vec<_>>());

        for d in &out {
            let group: Vec<&Candidate> = cands.iter().filter(|c| c.addr == d.addr).collect();
            let best = group.iter().map(|c| source_rank(c.source)).min().unwrap();
            prop_assert_eq!(source_rank(d.source), best);
            // Name: highest-priority named source, first in input order among equal priority.
            let named = group
                .iter()
                .filter(|c| c.name.as_ref().is_some_and(|n| !n.is_empty()))
                .min_by_key(|c| source_rank(c.source));
            match named {
                Some(c) => {
                    prop_assert!(d.has_name);
                    prop_assert_eq!(&d.raw_name, c.name.as_ref().unwrap());
                }
                None => {
                    prop_assert!(!d.has_name);
                    prop_assert_eq!(&d.raw_name, &fallback_name(d.addr));
                }
            }
            let is_entry = group.iter().any(|c| c.is_entry);
            let is_export = group.iter().any(|c| c.is_export);
            prop_assert_eq!(d.role, classify_role(is_entry, is_export, d.has_name, d.size));
        }
    }
}
