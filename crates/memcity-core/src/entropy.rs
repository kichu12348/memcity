//! Shannon entropy in bits per byte, rounded to 3 decimals. Empty input -> 0.0.

/// Shannon entropy of `bytes` in bits per byte, in `0.0..=8.0`, rounded to 3 decimal places.
/// Empty input returns exactly `0.0`.
pub fn entropy(bytes: &[u8]) -> f64 {
    if bytes.is_empty() {
        return 0.0;
    }
    let mut counts = [0u64; 256];
    for &b in bytes {
        counts[b as usize] += 1;
    }
    let n = bytes.len() as f64;
    let mut h = 0.0f64;
    for &c in counts.iter() {
        if c > 0 {
            let p = c as f64 / n;
            h -= p * p.log2();
        }
    }
    let h = h.clamp(0.0, 8.0);
    let r = (h * 1000.0).round() / 1000.0;
    // Normalize a possible negative zero.
    r.max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_is_zero() {
        assert_eq!(entropy(&[]), 0.0);
    }

    #[test]
    fn constant_is_zero() {
        assert_eq!(entropy(&[7u8; 100]), 0.0);
    }

    #[test]
    fn uniform_is_eight() {
        let v: Vec<u8> = (0..=255u8).collect();
        assert_eq!(entropy(&v), 8.0);
    }

    #[test]
    fn two_symbols_is_one_bit() {
        assert_eq!(entropy(&[0, 1, 0, 1]), 1.0);
    }
}
