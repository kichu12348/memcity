// Feature: memcity, Property 4: Entropy bounds and rounding
use memcity_core::entropy::entropy;
use proptest::prelude::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn entropy_is_bounded_and_rounded_to_3_decimals(bytes in proptest::collection::vec(any::<u8>(), 0..2048)) {
        let e = entropy(&bytes);
        prop_assert!((0.0..=8.0).contains(&e), "{}", e);
        prop_assert_eq!(e, (e * 1000.0).round() / 1000.0);
        if bytes.is_empty() {
            prop_assert_eq!(e, 0.0);
            prop_assert!(e.is_sign_positive());
        }
    }

    #[test]
    fn low_alphabet_entropy_is_bounded_by_alphabet_size(
        bytes in proptest::collection::vec(0u8..4, 1..1024)
    ) {
        let e = entropy(&bytes);
        prop_assert!(e <= 2.0);
    }
}

#[test]
fn empty_input_is_exactly_zero() {
    assert_eq!(entropy(&[]), 0.0);
}
