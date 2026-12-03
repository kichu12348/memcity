// Feature: memcity, Property 17: Address serialization round-trip
use memcity_core::hexaddr;
use proptest::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize, PartialEq)]
struct A {
    #[serde(with = "memcity_core::hexaddr")]
    v: u64,
}

#[derive(Debug, Serialize, Deserialize, PartialEq)]
struct O {
    #[serde(with = "memcity_core::hexaddr::option")]
    v: Option<u64>,
}

fn is_lower_hex_0x(s: &str) -> bool {
    match s.strip_prefix("0x") {
        Some(t) => !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
        None => false,
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn serialized_form_is_lowercase_0x_hex_and_round_trips(v in any::<u64>()) {
        let json = serde_json::to_string(&A { v }).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
        let s = parsed["v"].as_str().unwrap();
        prop_assert!(is_lower_hex_0x(s), "{}", s);
        prop_assert_eq!(hexaddr::from_hex(s), Some(v));
        let back: A = serde_json::from_str(&json).unwrap();
        prop_assert_eq!(back, A { v });
    }

    #[test]
    fn option_form_round_trips(v in proptest::option::of(any::<u64>())) {
        let json = serde_json::to_string(&O { v }).unwrap();
        let back: O = serde_json::from_str(&json).unwrap();
        prop_assert_eq!(back, O { v });
    }
}
