// Feature: memcity, Property 19: Address parsing validation
//
// For any input string, the `{addr}` parser accepts it exactly when it is a hexadecimal number
// with an optional `0x` prefix (and fits in 64 bits), and rejects it otherwise.
use memcity_server::addr::parse_addr;
use proptest::prelude::*;

/// Independent oracle built on `u128` arithmetic.
fn oracle(s: &str) -> Option<u64> {
    let digits = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")).unwrap_or(s);
    if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let trimmed = digits.trim_start_matches('0');
    if trimmed.len() > 16 {
        return None;
    }
    if trimmed.is_empty() {
        return Some(0);
    }
    u64::from_str_radix(trimmed, 16).ok()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn arbitrary_strings_match_the_oracle(s in ".{0,24}") {
        // Feature: memcity, Property 19: Address parsing validation
        prop_assert_eq!(parse_addr(&s).ok(), oracle(&s));
    }

    #[test]
    fn hex_like_strings_match_the_oracle(s in "(0[xX])?[0-9a-fA-Fg-z ]{0,20}") {
        // Feature: memcity, Property 19: Address parsing validation
        prop_assert_eq!(parse_addr(&s).ok(), oracle(&s));
    }

    #[test]
    fn every_u64_round_trips_in_every_spelling(v in any::<u64>()) {
        // Feature: memcity, Property 19: Address parsing validation
        prop_assert_eq!(parse_addr(&format!("{v:x}")), Ok(v));
        prop_assert_eq!(parse_addr(&format!("{v:X}")), Ok(v));
        prop_assert_eq!(parse_addr(&format!("0x{v:x}")), Ok(v));
        prop_assert_eq!(parse_addr(&format!("0X{v:X}")), Ok(v));
        prop_assert_eq!(parse_addr(&format!("0x{v:016x}")), Ok(v));
    }

    #[test]
    fn values_above_u64_are_rejected(extra in 1u8..=15, low in any::<u64>()) {
        // Feature: memcity, Property 19: Address parsing validation
        let s = format!("{extra:x}{low:016x}"); // 17 significant digits
        prop_assert!(parse_addr(&s).is_err());
        let prefixed = format!("0x{s}");
        prop_assert!(parse_addr(&prefixed).is_err());
    }
}

#[test]
fn edge_cases() {
    for bad in ["", "0x", "0X", "0x0x1", "xyz", "0xg", " 1", "1 ", "-1", "+1", "0x-1", "ï¼‘ï¼’", "0xï¼‘", "1_000"] {
        assert!(parse_addr(bad).is_err(), "{bad:?} should be rejected");
    }
    assert_eq!(parse_addr("0"), Ok(0));
    assert_eq!(parse_addr("0x0"), Ok(0));
    assert_eq!(parse_addr("ffffffffffffffff"), Ok(u64::MAX));
    assert!(parse_addr("10000000000000000").is_err());
    assert_eq!(parse_addr("0000000000000000000001"), Ok(1));
}

