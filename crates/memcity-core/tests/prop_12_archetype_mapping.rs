// Feature: memcity, Property 12: Archetype mapping follows role and size bucket
mod common;

use common::*;
use memcity_core::layout::archetype::{archetype_for, Archetype};
use memcity_core::layout::{RUIN_SIZE_THRESHOLD, STACK_THRESHOLD};
use memcity_core::FunctionRole;
use proptest::prelude::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn archetype_follows_role_then_size(role in arb_role(), size in arb_size()) {
        let (bm, _) = manifests();
        let got = archetype_for(role, size, &bm);
        let id = |s: &str| Some(Archetype::Id(s.to_string()));
        match role {
            FunctionRole::Entry => prop_assert_eq!(got, id("landmark_clocktower")),
            FunctionRole::Export => prop_assert_eq!(got, id("gate")),
            FunctionRole::Ruin if size < RUIN_SIZE_THRESHOLD => prop_assert_eq!(got, id("ruin_small")),
            FunctionRole::Ruin => prop_assert_eq!(got, id("ruin_tall")),
            FunctionRole::Function if size >= STACK_THRESHOLD => prop_assert_eq!(got, Some(Archetype::Stack)),
            FunctionRole::Function => {
                // The bucket whose manifest [min, max) contains size (null max = stack threshold).
                let want = bm.assets.iter().find(|a| {
                    a.role == "function" && a.size_range_bytes.is_some_and(|(min, max)| {
                        size >= min && size < max.unwrap_or(STACK_THRESHOLD)
                    })
                });
                prop_assert_eq!(got, Some(Archetype::Id(want.expect("bucket").id.clone())));
            }
        }
    }

    /// The same mapping holds for what the layout engine actually emits.
    #[test]
    fn layout_emits_the_mapped_archetype(t1 in arb_tier1()) {
        let (bm, _) = manifests();
        let l = run_layout(&t1);
        for (i, f) in t1.functions.iter().enumerate() {
            match archetype_for(f.role, f.size, &bm).unwrap() {
                Archetype::Id(id) => {
                    let b = l.buildings.iter().find(|b| b.func_index == Some(i)).expect("building");
                    prop_assert_eq!(&b.archetype, &id);
                    prop_assert_eq!(b.y_scale, 1.0);
                }
                Archetype::Stack => {
                    prop_assert!(l.stacks.iter().any(|s| s.func_index == i));
                    prop_assert!(!l.buildings.iter().any(|b| b.func_index == Some(i)));
                }
            }
        }
        for b in l.buildings.iter().filter(|b| b.string_index.is_some()) {
            prop_assert_eq!(&b.archetype, "sign");
        }
    }
}
