// Feature: memcity, Property 11: Buildings lie inside their district and never overlap
mod common;

use common::*;
use proptest::prelude::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    #[test]
    fn footprints_are_inside_the_district_and_disjoint(t1 in arb_tier1()) {
        let (bm, _) = manifests();
        let l = run_layout(&t1);
        let boxes = building_boxes(&l, &bm);
        prop_assert_eq!(find_overlap(&boxes), None);

        let rect_of = |sec: usize| {
            let d = l.districts.iter().find(|d| d.section_index == sec).expect("district for section");
            Rect2 { x0: d.rect.x, z0: d.rect.z, x1: d.rect.x + d.rect.width, z1: d.rect.z + d.rect.depth }
        };
        for (b, r) in l.buildings.iter().zip(&boxes) {
            let sec = match (b.func_index, b.string_index) {
                (Some(f), None) => t1.functions[f].section_index,
                (None, Some(s)) => t1.strings[s].section_index,
                _ => return Err(TestCaseError::fail("building must be a function xor a sign")),
            };
            prop_assert!(rect_of(sec).contains(r), "{:?} not inside {:?}", r, rect_of(sec));
        }
        for (s, r) in l.stacks.iter().zip(&boxes[l.buildings.len()..]) {
            prop_assert!(rect_of(t1.functions[s.func_index].section_index).contains(r));
        }
        // Every function and string is placed exactly once.
        prop_assert_eq!(l.buildings.len() + l.stacks.len(), t1.functions.len() + t1.strings.len());
    }

    /// Grid order: within a district, buildings come in ascending address order, row-major.
    #[test]
    fn grid_is_row_major_in_ascending_address_order(t1 in arb_tier1()) {
        let l = run_layout(&t1);
        for d in &l.districts {
            let funcs: Vec<(u64, f64, f64)> = l.buildings.iter()
                .filter(|b| b.func_index.map(|f| t1.functions[f].section_index) == Some(d.section_index))
                .map(|b| (t1.functions[b.func_index.unwrap()].addr, b.pos.x, b.pos.z))
                .collect();
            prop_assert!(funcs.windows(2).all(|w| w[0].0 <= w[1].0));
            // Row-major: z never decreases; within the same z, x increases.
            for w in funcs.windows(2) {
                prop_assert!(w[1].2 > w[0].2 || (w[1].2 == w[0].2 && w[1].1 > w[0].1));
            }
            let signs: Vec<u64> = l.buildings.iter()
                .filter(|b| b.string_index.map(|s| t1.strings[s].section_index) == Some(d.section_index))
                .map(|b| t1.strings[b.string_index.unwrap()].addr)
                .collect();
            prop_assert!(signs.windows(2).all(|w| w[0] <= w[1]));
        }
    }
}
