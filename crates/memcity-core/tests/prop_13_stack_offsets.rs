// Feature: memcity, Property 13: Stack piece vertical offsets
mod common;

use common::*;
use memcity_core::layout::stack::pieces;
use proptest::prelude::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]

    #[test]
    fn piece_k_is_at_k_times_stack_step(n_mid in 0u32..200, base_y in prop_oneof![Just(0.0f64), 0.0f64..50.0]) {
        let (bm, _) = manifests();
        let base_y = memcity_core::layout::quantize(base_y);
        let ps = pieces(&bm, base_y, n_mid);
        prop_assert_eq!(ps.len(), n_mid as usize + 2);
        for (k, p) in ps.iter().enumerate() {
            let expect = if k == 0 { "tier_base" } else if k == n_mid as usize + 1 { "tier_roof" } else { "tier_mid" };
            prop_assert_eq!(p.asset, expect);
            prop_assert_eq!(p.y, memcity_core::layout::quantize(base_y + k as f64 * bm.stack_step));
            prop_assert_eq!(p.y_scale, 1.0);
        }
    }

    /// For stacks the engine really emits: base on the ground, whole pieces at k * stackStep.
    #[test]
    fn engine_stacks_are_grounded_and_use_the_manifest_step(t1 in arb_tier1()) {
        let (bm, _) = manifests();
        let l = run_layout(&t1);
        for s in &l.stacks {
            prop_assert_eq!(s.base.y, 0.0);
            let ps = pieces(&bm, s.base.y, s.n_mid);
            prop_assert_eq!(ps.len(), s.n_mid as usize + 2);
            prop_assert_eq!(ps[1].y, bm.stack_step);
            prop_assert_eq!(ps.last().unwrap().y, (f64::from(s.n_mid) + 1.0) * bm.stack_step);
        }
    }
}
