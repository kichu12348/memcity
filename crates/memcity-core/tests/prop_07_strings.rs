// Feature: memcity, Property 7: Extracted strings satisfy the extraction contract
use memcity_core::strings::{extract, score, Collector, MAX_RECORDS, MAX_TEXT_CHARS, MIN_LEN};
use proptest::prelude::*;

fn printable(b: u8) -> bool {
    (0x20..=0x7E).contains(&b)
}

/// Byte buffers made of printable runs (some very long) separated by non-printable bytes.
fn buffer() -> impl Strategy<Value = Vec<u8>> {
    let run = prop_oneof![
        4 => proptest::collection::vec(0x20u8..=0x7E, 0..12),
        1 => proptest::collection::vec(0x20u8..=0x7E, 250..600),
    ];
    let sep = proptest::collection::vec(prop_oneof![0u8..0x20, 0x7Fu8..=0xFF], 1..4);
    proptest::collection::vec((run, sep), 0..40).prop_map(|parts| {
        let mut v = Vec::new();
        for (r, s) in parts {
            v.extend(r);
            v.extend(s);
        }
        v
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]

    #[test]
    fn extraction_matches_the_contract(bytes in buffer(), base in 0u64..0x1_0000_0000) {
        let recs = extract(&bytes, base, 7);
        // Independent reference: maximal printable runs of length >= MIN_LEN.
        let mut expected: Vec<(u64, usize)> = Vec::new();
        let mut i = 0;
        while i < bytes.len() {
            if printable(bytes[i]) {
                let s = i;
                while i < bytes.len() && printable(bytes[i]) { i += 1; }
                if i - s >= MIN_LEN { expected.push((base + s as u64, i - s)); }
            } else { i += 1; }
        }
        prop_assert_eq!(recs.len(), expected.len());
        for (r, (addr, run_len)) in recs.iter().zip(&expected) {
            prop_assert_eq!(r.addr, *addr);
            prop_assert_eq!(r.section_index, 7);
            prop_assert!(r.text.len() >= MIN_LEN && r.text.len() <= MAX_TEXT_CHARS);
            prop_assert!(r.text.bytes().all(printable));
            prop_assert_eq!(r.text.len(), (*run_len).min(MAX_TEXT_CHARS));
            prop_assert_eq!(r.truncated, *run_len > MAX_TEXT_CHARS);
            let off = (r.addr - base) as usize;
            prop_assert_eq!(r.text.as_bytes(), &bytes[off..off + r.text.len()]);
        }
        prop_assert!(recs.windows(2).all(|w| w[0].addr < w[1].addr));
    }

    #[test]
    fn collector_keeps_meaningful_deduplicated_top_strings_in_address_order(
        n in 0usize..2500,
        dup_every in 1usize..6,
        noise in any::<bool>(),
    ) {
        let mut data: Vec<u8> = Vec::new();
        for i in 0..n {
            // Every `dup_every`-th string repeats the previous text.
            let k = if i % dup_every == 0 && i > 0 { i - 1 } else { i };
            data.extend_from_slice(format!("string number {k}").as_bytes());
            data.push(0);
            if noise { data.extend_from_slice(b"$$$$$$$$\0"); }
        }
        let mut c = Collector::new();
        c.add_section(&data, 0x1000, 2);
        let (kept, total) = c.finish();
        prop_assert!(kept.len() <= MAX_RECORDS);
        prop_assert!(total >= kept.len());
        prop_assert!(kept.windows(2).all(|w| w[0].addr < w[1].addr));
        let mut texts: Vec<&str> = kept.iter().map(|r| r.text.as_str()).collect();
        let before = texts.len();
        texts.sort_unstable();
        texts.dedup();
        prop_assert_eq!(texts.len(), before, "kept strings are deduplicated");
        for r in &kept {
            prop_assert!(r.text.len() >= MIN_LEN);
            prop_assert!(score(r.text.as_bytes()).is_some(), "noise kept: {:?}", r.text);
            prop_assert_eq!(r.section_index, 2);
            let off = (r.addr - 0x1000) as usize;
            prop_assert_eq!(r.text.as_bytes(), &data[off..off + r.text.len()]);
        }
    }
}