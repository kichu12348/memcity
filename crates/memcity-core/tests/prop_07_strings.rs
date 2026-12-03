// Feature: memcity, Property 7: Extracted strings satisfy the extraction contract
use memcity_core::strings::{extract, select, MAX_RECORDS, MAX_TEXT_CHARS, MIN_LEN};
use memcity_core::StringRecord;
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
    fn select_caps_at_5000_keeps_ascending_order_and_reports_total(n in 0usize..7000, rev in any::<bool>()) {
        let mut all: Vec<StringRecord> = (0..n)
            .map(|i| StringRecord { addr: 0x1000 + (i as u64) * 8, section_index: 0, text: "abcd".into(), truncated: false })
            .collect();
        if rev { all.reverse(); }
        let (kept, total) = select(all);
        prop_assert_eq!(total, n);
        prop_assert!(total >= kept.len());
        prop_assert_eq!(kept.len(), n.min(MAX_RECORDS));
        prop_assert!(kept.windows(2).all(|w| w[0].addr < w[1].addr));
        if n > 0 { prop_assert_eq!(kept[0].addr, 0x1000); }
    }
}
