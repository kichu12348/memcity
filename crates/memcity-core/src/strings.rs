//! Rodata string extraction.
//!
//! A printable run of at least [`MIN_LEN`] bytes is a candidate. Only the top [`MAX_RECORDS`]
//! meaningful, deduplicated candidates become signs, so a 200 MB binary with millions of strings
//! still produces a small city. [`Collector`] works on borrowed section bytes and keeps a bounded
//! pool, so memory stays proportional to the cap, not to the binary.
use crate::StringRecord;
use std::collections::HashSet;

pub const MIN_LEN: usize = 4;
pub const MAX_TEXT_CHARS: usize = 256;
/// Strings kept in the city (signs).
pub const MAX_RECORDS: usize = 1_200;
/// The candidate pool is pruned back to `MAX_RECORDS` when it reaches this many entries.
const POOL_LIMIT: usize = MAX_RECORDS * 16;

#[inline]
fn printable(b: u8) -> bool {
    (0x20..=0x7E).contains(&b)
}

/// Scan `bytes` (file-backed section bytes starting at virtual address `base_addr`) for runs of
/// >= 4 printable ASCII bytes (0x20..=0x7E). Returns ALL records in ascending address order.
///
/// Text is truncated to `MAX_TEXT_CHARS` characters; `truncated` is set exactly when the run was longer.
pub fn extract(bytes: &[u8], base_addr: u64, section_index: usize) -> Vec<StringRecord> {
    let mut out = Vec::new();
    for (start, len) in runs(bytes) {
        let keep = len.min(MAX_TEXT_CHARS);
        out.push(StringRecord {
            addr: base_addr.wrapping_add(start as u64),
            section_index,
            text: to_text(&bytes[start..start + keep]),
            truncated: len > MAX_TEXT_CHARS,
        });
    }
    out
}

fn to_text(b: &[u8]) -> String {
    // Printable ASCII only, so the bytes are always valid UTF-8.
    b.iter().map(|&c| c as char).collect()
}

/// `(start, len)` of every maximal printable run of at least `MIN_LEN` bytes.
fn runs(bytes: &[u8]) -> impl Iterator<Item = (usize, usize)> + '_ {
    let mut i = 0usize;
    std::iter::from_fn(move || {
        while i < bytes.len() {
            if !printable(bytes[i]) {
                i += 1;
                continue;
            }
            let start = i;
            while i < bytes.len() && printable(bytes[i]) {
                i += 1;
            }
            if i - start >= MIN_LEN {
                return Some((start, i - start));
            }
        }
        None
    })
}

/// Interest score of a printable run, or `None` when it is noise (not "meaningful").
///
/// A run needs at least 3 letters, at least 3 distinct byte values, and at least 60% letters,
/// digits and spaces. Longer and more alphabetic runs score higher. Integer arithmetic only.
pub fn score(text: &[u8]) -> Option<u32> {
    let len = text.len();
    let letters = text.iter().filter(|b| b.is_ascii_alphabetic()).count();
    let wordy = text.iter().filter(|b| b.is_ascii_alphanumeric() || **b == b' ').count();
    if letters < 3 || wordy * 100 < len * 60 {
        return None;
    }
    let mut seen = [false; 128];
    let mut distinct = 0;
    for &b in text {
        let slot = &mut seen[usize::from(b & 0x7f)];
        if !*slot {
            *slot = true;
            distinct += 1;
        }
    }
    if distinct < 3 {
        return None;
    }
    let capped = len.min(96) as u32;
    Some(capped * 4 + (letters * 100 / len) as u32)
}

struct Candidate<'a> {
    score: u32,
    addr: u64,
    section_index: usize,
    text: &'a [u8],
    truncated: bool,
}

/// Streaming top-N selection of meaningful, deduplicated strings across sections.
pub struct Collector<'a> {
    pool: Vec<Candidate<'a>>,
    seen: HashSet<&'a [u8]>,
    /// Candidates scoring below this can no longer enter the top `MAX_RECORDS`.
    floor: u32,
    total: usize,
}

impl Default for Collector<'_> {
    fn default() -> Self {
        Collector { pool: Vec::new(), seen: HashSet::new(), floor: 0, total: 0 }
    }
}

impl<'a> Collector<'a> {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds every candidate of one section. Sections should be added in a fixed order.
    pub fn add_section(&mut self, bytes: &'a [u8], base_addr: u64, section_index: usize) {
        for (start, len) in runs(bytes) {
            let keep = len.min(MAX_TEXT_CHARS);
            let text = &bytes[start..start + keep];
            let Some(score) = score(text) else { continue };
            if score < self.floor || !self.seen.insert(text) {
                continue;
            }
            self.total += 1;
            self.pool.push(Candidate {
                score,
                addr: base_addr.wrapping_add(start as u64),
                section_index,
                text,
                truncated: len > MAX_TEXT_CHARS,
            });
            if self.pool.len() >= POOL_LIMIT {
                self.prune();
            }
        }
    }

    fn order(a: &Candidate<'_>, b: &Candidate<'_>) -> std::cmp::Ordering {
        b.score.cmp(&a.score).then(a.addr.cmp(&b.addr)).then(a.section_index.cmp(&b.section_index))
    }

    fn prune(&mut self) {
        if self.pool.len() <= MAX_RECORDS {
            return;
        }
        self.pool.select_nth_unstable_by(MAX_RECORDS, Self::order);
        self.pool.truncate(MAX_RECORDS);
        self.floor = self.pool.iter().map(|c| c.score).min().unwrap_or(0);
        self.seen = self.pool.iter().map(|c| c.text).collect();
    }

    /// `(records in ascending address order, total distinct meaningful strings seen)`.
    pub fn finish(mut self) -> (Vec<StringRecord>, usize) {
        self.pool.sort_by(Self::order);
        self.pool.truncate(MAX_RECORDS);
        self.pool.sort_by_key(|c| (c.addr, c.section_index));
        let records = self
            .pool
            .iter()
            .map(|c| StringRecord {
                addr: c.addr,
                section_index: c.section_index,
                text: to_text(c.text),
                truncated: c.truncated,
            })
            .collect();
        (records, self.total)
    }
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

    #[test]
    fn noise_is_not_meaningful() {
        assert!(score(b"aaaaaaaa").is_none());
        assert!(score(b"!@#$%^&*").is_none());
        assert!(score(b"1234").is_none());
        assert!(score(b"Hello, memcity!").is_some());
    }

    #[test]
    fn collector_dedups_and_caps() {
        let mut data = Vec::new();
        for i in 0..3_000 {
            data.extend_from_slice(format!("string number {i}\0").as_bytes());
        }
        // A duplicate of an early string.
        data.extend_from_slice(b"string number 7\0");
        let mut c = Collector::new();
        c.add_section(&data, 0x1000, 1);
        let (recs, total) = c.finish();
        assert_eq!(recs.len(), MAX_RECORDS);
        assert_eq!(total, 3_000);
        assert!(recs.windows(2).all(|w| w[0].addr < w[1].addr));
        let mut texts: Vec<&str> = recs.iter().map(|r| r.text.as_str()).collect();
        texts.sort_unstable();
        texts.dedup();
        assert_eq!(texts.len(), recs.len());
    }

    #[test]
    fn collector_is_deterministic() {
        let mut data = Vec::new();
        for i in 0..40_000 {
            data.extend_from_slice(format!("entry {} of {}\0", i % 25_000, i % 7).as_bytes());
        }
        let run = || {
            let mut c = Collector::new();
            c.add_section(&data, 0, 0);
            c.finish()
        };
        assert_eq!(run(), run());
        assert_eq!(run().0.len(), MAX_RECORDS);
    }
}
