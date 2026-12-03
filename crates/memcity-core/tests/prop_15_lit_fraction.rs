// Feature: memcity, Property 15: Lit fraction bounds by role
mod common;

use common::*;
use memcity_core::layout::lit::lit_fraction;
use memcity_core::FunctionRole;
use proptest::prelude::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn formula_and_ruin_bound(role in arb_role(), e in 0.0f64..=8.0) {
        let lit = lit_fraction(role, e);
        match role {
            FunctionRole::Ruin => prop_assert!(lit <= 0.10),
            _ => {
                prop_assert_eq!(lit, (0.15 + (e / 8.0) * 0.80).clamp(0.15, 0.95));
                prop_assert!((0.15..=0.95).contains(&lit));
            }
        }
    }

    /// What the engine emits: buildings use the formula; one lit value per stack (it has one field).
    #[test]
    fn engine_lit_fractions(t1 in arb_tier1()) {
        let l = run_layout(&t1);
        let roles = effective(&t1);
        for b in l.buildings.iter().filter(|b| b.func_index.is_some()) {
            let i = b.func_index.unwrap();
            let f = &t1.functions[i];
            prop_assert_eq!(b.lit_fraction, lit_fraction(roles[i], f.entropy));
            if roles[i] == FunctionRole::Ruin {
                prop_assert!(b.lit_fraction <= 0.10);
            }
        }
        for s in &l.stacks {
            let f = &t1.functions[s.func_index];
            prop_assert_eq!(s.lit_fraction, lit_fraction(roles[s.func_index], f.entropy));
        }
        for b in l.buildings.iter().filter(|b| b.string_index.is_some()) {
            prop_assert!((0.0..=1.0).contains(&b.lit_fraction));
        }
    }
}
