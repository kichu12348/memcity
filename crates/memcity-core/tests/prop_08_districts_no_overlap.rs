// Feature: memcity, Property 8: Districts never overlap
mod common;

use common::*;
use proptest::prelude::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    #[test]
    fn no_two_district_rects_overlap(t1 in arb_tier1()) {
        let l = run_layout(&t1);
        let rects: Vec<Rect2> = l.districts.iter()
            .map(|d| Rect2 { x0: d.rect.x, z0: d.rect.z, x1: d.rect.x + d.rect.width, z1: d.rect.z + d.rect.depth })
            .collect();
        prop_assert_eq!(find_overlap(&rects), None);
        // One district per section that has a function or a string, in ascending vaddr order.
        let mut expected: Vec<usize> = (0..t1.sections.len())
            .filter(|&i| t1.functions.iter().any(|f| f.section_index == i) || t1.strings.iter().any(|s| s.section_index == i))
            .collect();
        expected.sort_by_key(|&i| (t1.sections[i].vaddr, i));
        let got: Vec<usize> = l.districts.iter().map(|d| d.section_index).collect();
        prop_assert_eq!(got, expected);
        for d in &l.districts {
            prop_assert_eq!(&d.label, &t1.sections[d.section_index].name);
        }
    }
}
