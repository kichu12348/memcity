//! `{addr}` path-segment parsing (Req 14.7).
//!
//! Accepts exactly: an optional `0x`/`0X` prefix followed by one or more hex digits whose value fits in a `u64`.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddrError {
    Empty,
    NotHex,
    Overflow,
}

impl std::fmt::Display for AddrError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AddrError::Empty => write!(f, "address is empty"),
            AddrError::NotHex => write!(f, "address must be hexadecimal with an optional 0x prefix"),
            AddrError::Overflow => write!(f, "address does not fit in 64 bits"),
        }
    }
}

impl std::error::Error for AddrError {}

pub fn parse_addr(s: &str) -> Result<u64, AddrError> {
    let digits = s
        .strip_prefix("0x")
        .or_else(|| s.strip_prefix("0X"))
        .unwrap_or(s);
    if digits.is_empty() {
        return Err(AddrError::Empty);
    }
    let mut value: u64 = 0;
    for b in digits.bytes() {
        let d = match b {
            b'0'..=b'9' => b - b'0',
            b'a'..=b'f' => b - b'a' + 10,
            b'A'..=b'F' => b - b'A' + 10,
            _ => return Err(AddrError::NotHex),
        };
        value = value
            .checked_mul(16)
            .and_then(|v| v.checked_add(u64::from(d)))
            .ok_or(AddrError::Overflow)?;
    }
    Ok(value)
}
