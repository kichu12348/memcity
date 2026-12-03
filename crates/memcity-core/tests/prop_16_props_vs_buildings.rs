// Feature: memcity, Property 16: Props never overlap buildings
mod common;

use common::*;
use proptest::prelude::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    #[test]
    fn no_prop_footprint_overlaps_a_building_footprint(t1 in arb_tier1()) {
        let (bm, pm) = manifests();
        let l = run_layout(&t1);
        let buildings = building_boxes(&l, &bm);
        let props = prop_boxes(&l, &pm);
        prop_assert_eq!(find_overlap_between(&props, &buildings), None);
    }

    /// Stronger: props do not overlap each other either (beyond rotation quantization noise).
    #[test]
    fn props_do_not_overlap_each_other(t1 in arb_tier1()) {
        let (_, pm) = manifests();
        let l = run_layout(&t1);
        let props: Vec<Rect2> = prop_boxes(&l, &pm).iter().map(|b| b.shrunk(0.002)).collect();
        prop_assert_eq!(find_overlap(&props), None);
    }

    /// Required props exist: tombstone + wisp per ruin, wisp per high-entropy building, 4 pumpkins per clocktower/gate.
    #[test]
    fn required_props_are_present(t1 in arb_tier1()) {
        use memcity_core::FunctionRole::*;
        let l = run_layout(&t1);
        let roles = effective(&t1);
        let n = |name: &str| l.props.iter().filter(|p| p.name == name).count();
        let placed = |i: usize| l.buildings.iter().any(|b| b.func_index == Some(i));
        let ruins = t1.functions.iter().enumerate().filter(|(i, _)| roles[*i] == Ruin && placed(*i)).count();
        let special = t1.functions.iter().enumerate().filter(|(i, _)| matches!(roles[*i], Entry | Export) && placed(*i)).count();
        let high = t1.functions.iter().enumerate()
            .filter(|(i, f)| roles[*i] != Ruin && f.entropy >= 7.0 && (placed(*i) || l.stacks.iter().any(|s| s.func_index == *i)))
            .count();
        prop_assert_eq!(n("prop_tombstone"), ruins);
        prop_assert_eq!(n("prop_pumpkin"), 4 * special);
        prop_assert_eq!(n("prop_wisp"), ruins + high);
        prop_assert_eq!(l.districts.iter().any(|d| d.special), special > 0);
    }
}
