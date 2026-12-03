// Feature: memcity, Property 10: Layout determinism
mod common;

use common::*;
use memcity_fixtures::{elf, pe};
use proptest::prelude::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    #[test]
    fn two_runs_serialize_to_identical_bytes(t1 in arb_tier1()) {
        prop_assert_eq!(layout_bytes(&t1), layout_bytes(&t1));
        // A clone (fresh allocation, same content) also gives the same bytes.
        prop_assert_eq!(layout_bytes(&t1), layout_bytes(&t1.clone()));
    }

    /// Whatever the parser makes of (mutated) binary bytes, the layout of the result is reproducible.
    #[test]
    fn layout_of_parsed_bytes_is_reproducible(
        which in any::<bool>(),
        edits in proptest::collection::vec((any::<u32>(), any::<u8>()), 0..8),
    ) {
        let mut bytes = if which { pe::build() } else { elf::build() };
        for (pos, val) in edits {
            let p = pos as usize % bytes.len();
            bytes[p] = val;
        }
        if let Ok(t1) = memcity_core::parse(&bytes) {
            let again = memcity_core::parse(&bytes).unwrap();
            prop_assert_eq!(layout_bytes(&t1), layout_bytes(&again));
        }
    }
}
