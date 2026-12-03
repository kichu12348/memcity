// Feature: memcity, Property 6: Demangling always yields a non-empty name and falls back to raw
use memcity_core::demangle::demangle;
use proptest::prelude::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn non_empty_for_any_non_empty_input(raw in ".{1,60}") {
        prop_assert!(!demangle(&raw).is_empty());
    }

    #[test]
    fn non_empty_for_mangled_looking_input(raw in "_Z[A-Za-z0-9_]{0,40}") {
        prop_assert!(!demangle(&raw).is_empty());
    }

    #[test]
    fn plain_names_fall_back_to_raw(raw in "[a-zA-Z][a-zA-Z0-9_]{0,30}") {
        prop_assume!(!raw.starts_with("_Z") && !raw.starts_with("_R"));
        prop_assert_eq!(demangle(&raw), raw);
    }

    #[test]
    fn fallback_names_are_unchanged(addr in any::<u64>()) {
        let raw = format!("sub_{addr:x}");
        prop_assert_eq!(demangle(&raw), raw);
    }

    #[test]
    fn legacy_rust_symbols_lose_their_hash(
        segs in proptest::collection::vec("[a-z][a-z0-9]{0,8}", 1..5),
        hash in "[0-9a-f]{16}",
    ) {
        let mut mangled = String::from("_ZN");
        for s in &segs {
            mangled.push_str(&format!("{}{}", s.len(), s));
        }
        mangled.push_str(&format!("17h{hash}E"));
        prop_assert_eq!(demangle(&mangled), segs.join("::"));
    }
}
