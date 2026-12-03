//! Lowercase `0x`-prefixed hex (de)serialization for u64 values (addresses, sizes, offsets).
use serde::{de, Deserialize, Deserializer, Serializer};

pub fn to_hex(v: u64) -> String {
    format!("{v:#x}")
}

pub fn from_hex(s: &str) -> Option<u64> {
    let t = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")).unwrap_or(s);
    if t.is_empty() || !t.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u64::from_str_radix(t, 16).ok()
}

pub fn serialize<S: Serializer>(v: &u64, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(&to_hex(*v))
}

pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<u64, D::Error> {
    let s = String::deserialize(d)?;
    from_hex(&s).ok_or_else(|| de::Error::custom(format!("invalid hex address: {s}")))
}

/// For `Option<u64>` fields: `#[serde(with = "crate::hexaddr::option")]`.
pub mod option {
    use super::*;
    pub fn serialize<S: Serializer>(v: &Option<u64>, s: S) -> Result<S::Ok, S::Error> {
        match v {
            Some(v) => s.serialize_str(&to_hex(*v)),
            None => s.serialize_none(),
        }
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<u64>, D::Error> {
        let o = Option::<String>::deserialize(d)?;
        match o {
            None => Ok(None),
            Some(s) => from_hex(&s)
                .map(Some)
                .ok_or_else(|| de::Error::custom(format!("invalid hex address: {s}"))),
        }
    }
}
