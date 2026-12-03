// Feature: memcity, Property 14: Stack height monotonicity and dominance
mod common;

use common::*;
use memcity_core::layout::stack::{n_mid, total_height};
use memcity_core::layout::STACK_THRESHOLD;
use proptest::prelude::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn n_mid_is_monotone_and_grows_per_doubling(s1 in STACK_THRESHOLD..(1u64 << 40), extra in 0u64..(1u64 << 40)) {
        let (bm, _) = manifests();
        let s2 = s1 + extra;
        let (n1, n2) = (n_mid(&bm, s1).unwrap(), n_mid(&bm, s2).unwrap());
        prop_assert!(n2 >= n1);
        // At least +1 for each doubling above the threshold.
        if s2 >= s1.saturating_mul(2) {
            prop_assert!(n2 >= n1 + 1, "{} -> {}: {} -> {}", s1, s2, n1, n2);
        }
        let mut k = 0u32;
        while s1.checked_mul(1 << (k + 1)).is_some_and(|d| d <= s2) { k += 1; }
        prop_assert!(n2 >= n1 + k);
    }

    #[test]
    fn every_stack_is_taller_than_the_mega_tower(size in STACK_THRESHOLD..(1u64 << 45)) {
        let (bm, _) = manifests();
        let n = n_mid(&bm, size).unwrap();
        let mega = bm.asset("mega_tower").unwrap().native_height;
        prop_assert!(total_height(&bm, n).unwrap() > mega);
    }

    #[test]
    fn engine_stacks_dominate_mega_tower(t1 in arb_tier1()) {
        let (bm, _) = manifests();
        let mega = bm.asset("mega_tower").unwrap().native_height;
        let l = run_layout(&t1);
        for s in &l.stacks {
            prop_assert!(total_height(&bm, s.n_mid).unwrap() > mega);
            prop_assert_eq!(Some(s.n_mid), n_mid(&bm, t1.functions[s.func_index].size));
        }
    }
}

#[test]
fn threshold_example() {
    let (bm, _) = manifests();
    assert_eq!(n_mid(&bm, STACK_THRESHOLD), Some(17));
    assert_eq!(n_mid(&bm, 2 * STACK_THRESHOLD), Some(18));
    assert_eq!(n_mid(&bm, 2 * STACK_THRESHOLD - 1), Some(17));
}
