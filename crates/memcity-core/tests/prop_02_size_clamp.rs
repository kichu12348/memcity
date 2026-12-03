// Feature: memcity, Property 2: Function size never exceeds its section
use memcity_core::parser::discovery::{discover, Candidate};
use memcity_core::{DiscoverySource, Section, SectionFlags, SectionType};
use proptest::prelude::*;

fn section(i: u64, vsize: u64, exec: bool) -> Section {
    Section {
        name: format!(".s{i}"),
        vaddr: 0x1000 + i * 0x1000,
        vsize,
        file_offset: 0,
        file_size: vsize,
        section_type: if exec { SectionType::Code } else { SectionType::Data },
        flags: SectionFlags { r: true, w: !exec, x: exec },
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]

    #[test]
    fn addr_plus_size_never_exceeds_section_end(
        sizes in proptest::collection::vec((1u64..0x1000, any::<bool>()), 1..5),
        raw in proptest::collection::vec(
            (0u64..0x6000, prop_oneof![Just(DiscoverySource::Symbol), Just(DiscoverySource::ExceptionTable), Just(DiscoverySource::Export), Just(DiscoverySource::Entry)],
             proptest::option::of(0u64..0x100000), proptest::option::of(0u64..0x100000)),
            0..40),
    ) {
        let secs: Vec<Section> = sizes.iter().enumerate().map(|(i, (v, x))| section(i as u64, *v, *x)).collect();
        let cands: Vec<Candidate> = raw
            .into_iter()
            .map(|(addr, source, symbol_size, range_size)| {
                let mut c = Candidate::new(0x1000 + addr, source);
                c.symbol_size = symbol_size;
                c.range_size = range_size;
                c
            })
            .collect();
        for d in discover(&secs, &cands) {
            let s = &secs[d.section_index];
            prop_assert!(s.flags.x);
            prop_assert!(d.addr >= s.vaddr && d.addr < s.vaddr + s.vsize);
            prop_assert!(d.size >= 1);
            prop_assert!(d.addr + d.size <= s.vaddr + s.vsize, "{:#x}+{:#x} > {:#x}", d.addr, d.size, s.vaddr + s.vsize);
        }
    }
}
