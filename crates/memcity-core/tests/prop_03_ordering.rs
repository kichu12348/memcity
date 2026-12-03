// Feature: memcity, Property 3: Function and string ordering
use memcity_core::parse;
use memcity_core::parser::discovery::{discover, Candidate};
use memcity_core::{DiscoverySource, Section, SectionFlags, SectionType};
use memcity_fixtures::{elf, pe};
use proptest::prelude::*;

fn source() -> impl Strategy<Value = DiscoverySource> {
    prop_oneof![
        Just(DiscoverySource::Symbol),
        Just(DiscoverySource::ExceptionTable),
        Just(DiscoverySource::Export),
        Just(DiscoverySource::Entry),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]

    /// Candidates arrive in arbitrary order; records come out strictly ascending.
    #[test]
    fn discovery_output_is_ascending(addrs in proptest::collection::vec((0x1000u64..0x2000, source()), 0..60)) {
        let secs = vec![Section {
            name: ".text".into(), vaddr: 0x1000, vsize: 0x1000, file_offset: 0, file_size: 0x1000,
            section_type: SectionType::Code, flags: SectionFlags { r: true, w: false, x: true },
        }];
        let cands: Vec<Candidate> = addrs.into_iter().map(|(a, s)| Candidate::new(a, s)).collect();
        let out = discover(&secs, &cands);
        prop_assert!(out.windows(2).all(|w| w[0].addr < w[1].addr));
    }

    /// Whatever the parser accepts from mutated PE/ELF bytes, functions and strings are ascending.
    #[test]
    fn parsed_functions_and_strings_are_ascending(
        which in any::<bool>(),
        edits in proptest::collection::vec((any::<u32>(), any::<u8>()), 0..12),
    ) {
        let mut bytes = if which { pe::build() } else { elf::build() };
        for (pos, val) in edits {
            let p = pos as usize % bytes.len();
            bytes[p] = val;
        }
        if let Ok(t1) = parse(&bytes) {
            prop_assert!(t1.functions.windows(2).all(|w| w[0].addr < w[1].addr));
            prop_assert!(t1.strings.windows(2).all(|w| w[0].addr <= w[1].addr));
            prop_assert!(t1.strings_total >= t1.strings.len());
        }
    }
}

#[test]
fn unmutated_fixtures_are_ascending() {
    for bytes in [pe::build(), elf::build()] {
        let t1 = parse(&bytes).unwrap();
        assert!(t1.functions.windows(2).all(|w| w[0].addr < w[1].addr));
        assert!(t1.strings.windows(2).all(|w| w[0].addr < w[1].addr));
    }
}
