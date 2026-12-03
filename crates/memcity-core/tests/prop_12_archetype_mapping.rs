// Feature: memcity, Property 12: Archetype mapping follows effective role and the per-binary skyline
mod common;
use common::*;
use memcity_core::layout::archetype::{fixed_for, Archetype, LADDER};
use memcity_core::layout::{RUIN_SIZE_THRESHOLD, STACK_THRESHOLD};
use memcity_core::FunctionRole;
use proptest::prelude::*;
proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]
    #[test]
    fn fixed_roles_map_to_their_assets(role in arb_role(), size in arb_size()) {
        let (bm, _) = manifests();
        let got = fixed_for(role, size, &bm);
        let id = |s: &str| Some(Archetype::Id(s.to_string()));
        match role {
            FunctionRole::Entry => prop_assert_eq!(got, id("landmark_clocktower")),
            FunctionRole::Export => prop_assert_eq!(got, id("gate")),
            FunctionRole::Ruin if size < RUIN_SIZE_THRESHOLD => prop_assert_eq!(got, id("ruin_small")),
            FunctionRole::Ruin => prop_assert_eq!(got, id("ruin_tall")),
            FunctionRole::Function if size >= STACK_THRESHOLD => prop_assert_eq!(got, Some(Archetype::Stack)),
            FunctionRole::Function => prop_assert_eq!(got, None),
        }
    }
    /// What the layout emits follows the effective role; regular functions use the skyline ladder.
    #[test]
    fn layout_emits_the_mapped_archetype(t1 in arb_tier1()) {
        let (bm, _) = manifests();
        let l = run_layout(&t1);
        let roles = effective(&t1);
        for (i, f) in t1.functions.iter().enumerate() {
            let b = l.buildings.iter().find(|b| b.func_index == Some(i));
            let stack = l.stacks.iter().find(|s| s.func_index == i);
            match roles[i] {
                FunctionRole::Function if f.size >= STACK_THRESHOLD => {
                    prop_assert!(stack.is_some() && b.is_none());
                }
                FunctionRole::Function => {
                    let b = b.expect("building");
                    prop_assert!(LADDER.contains(&b.archetype.as_str()), "{}", b.archetype);
                    prop_assert!(b.y_scale >= 0.6 && b.y_scale <= 1.7, "yScale {}", b.y_scale);
                }
                other => {
                    let b = b.expect("building");
                    prop_assert_eq!(b.y_scale, 1.0);
                    let want = fixed_for(other, f.size, &bm).unwrap();
                    prop_assert_eq!(Archetype::Id(b.archetype.clone()), want);
                }
            }
        }
        for b in l.buildings.iter().filter(|b| b.string_index.is_some()) {
            prop_assert_eq!(&b.archetype, "sign");
        }
    }
}
