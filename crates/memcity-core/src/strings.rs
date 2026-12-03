//! Rodata string extraction.
use crate::StringRecord;

pub const MIN_LEN: usize = 4;
pub const MAX_TEXT_CHARS: usize = 256;
pub const MAX_RECORDS: usize = 5000;

#[inline]
fn printable(b: u8) -> bool {
    (0x20..=0x7E).contains(&b)
}

/// Scan `bytes` (file-backed section bytes starting at virtual address `base_addr`) for runs of
/// >= 4 printable ASCII bytes (0x20..=0x7E). Returns ALL records in ascending address order
/// (callers cap to MAX_RECORDS and track the total, see [`select`]).
///
/// Text is truncated to `MAX_TEXT_CHARS` characters; `truncated` is set exactly when the run was longer.
pub fn extract(bytes: &[u8], base_addr: u64, section_index: usize) -> Vec<StringRecord> {
    let mut out = Vec::new();
    let mut i = 0usize;
    let n = bytes.len();
    while i < n {
        if !printable(bytes[i]) {
            i += 1;
            continue;
        }
        let start = i;
        while i < n && printable(bytes[i]) {
            i += 1;
        }
        let len = i - start;
        if len >= MIN_LEN {
            let keep = len.min(MAX_TEXT_CHARS);
            // Printable ASCII only, so the bytes are always valid UTF-8.
            let text: String = bytes[start..start + keep].iter().map(|&b| b as char).collect();
            out.push(StringRecord {
                addr: base_addr.wrapping_add(start as u64),
                section_index,
                text,
                truncated: len > MAX_TEXT_CHARS,
            });
        }
    }
    out
}

/// Order records by ascending address and apply the cap: returns `(first MAX_RECORDS, total found)`.
pub fn select(mut all: Vec<StringRecord>) -> (Vec<StringRecord>, usize) {
    all.sort_by_key(|r| r.addr);
    let total = all.len();
    all.truncate(MAX_RECORDS);
    (all, total)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basic() {
        let r = extract(b"\0\0abc\0hello\0wo\0world!!", 0x1000, 3);
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].addr, 0x1000 + 6);
        assert_eq!(r[0].text, "hello");
        assert_eq!(r[0].section_index, 3);
        assert_eq!(r[1].text, "world!!");
        assert!(!r[1].truncated);
    }

    #[test]
    fn truncation() {
        let long = vec![b'a'; 300];
        let r = extract(&long, 0, 0);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].text.len(), 256);
        assert!(r[0].truncated);
        let exact = vec![b'a'; 256];
        assert!(!extract(&exact, 0, 0)[0].truncated);
    }
}
