// Feature: memcity, Property 5: Role assignment is total with fixed precedence
use memcity_core::parser::discovery::{classify_role, discover, Candidate};
use memcity_core::roles::RUIN_STUB_MAX_BYTES;
use memcity_core::{DiscoverySource, FunctionRole, Section, SectionFlags, SectionType};
use proptest::prelude::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn precedence_entry_export_ruin_function(is_entry in any::<bool>(), is_export in any::<bool>(), has_name in any::<bool>(), size in 0u64..64) {
        let role = classify_role(is_entry, is_export, has_name, size);
        let expected = if is_entry {
            FunctionRole::Entry
        } else if is_export {
            FunctionRole::Export
        } else if !has_name && size <= RUIN_STUB_MAX_BYTES {
            FunctionRole::Ruin
        } else {
            FunctionRole::Function
        };
        prop_assert_eq!(role, expected);
    }

    #[test]
    fn discovered_role_follows_precedence(is_entry in any::<bool>(), is_export in any::<bool>(), name in proptest::option::of("[a-z]{1,5}"), size in 1u64..0x40) {
        let secs = vec![Section {
            name: ".text".into(), vaddr: 0x1000, vsize: 0x100, file_offset: 0, file_size: 0x100,
            section_type: SectionType::Code, flags: SectionFlags { r: true, w: false, x: true },
        }];
        let mut c = Candidate::new(0x1010, DiscoverySource::Symbol);
        c.symbol_size = Some(size);
        c.is_entry = is_entry;
        c.is_export = is_export;
        c.name = name.clone();
        let out = discover(&secs, &[c]);
        prop_assert_eq!(out.len(), 1);
        prop_assert_eq!(out[0].size, size);
        prop_assert_eq!(out[0].role, classify_role(is_entry, is_export, name.is_some(), size));
    }
}

#[test]
fn all_eight_combinations_are_covered_exactly_once() {
    use FunctionRole::*;
    let mut seen = Vec::new();
    for e in [false, true] {
        for x in [false, true] {
            for n in [false, true] {
                seen.push(((e, x, n), classify_role(e, x, n, 0)));
            }
        }
    }
    assert_eq!(seen.len(), 8);
    assert_eq!(seen.iter().filter(|(_, r)| *r == Entry).count(), 4);
    assert_eq!(seen.iter().filter(|(_, r)| *r == Export).count(), 2);
    assert_eq!(seen.iter().filter(|(_, r)| *r == Ruin).count(), 1);
    assert_eq!(seen.iter().filter(|(_, r)| *r == Function).count(), 1);
}
