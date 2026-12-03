//! Per-binary skyline: archetype and height of every regular function, from the binary's own
//! size distribution instead of fixed byte buckets.
//!
//! * Regular functions are ranked by byte size (ties by address). The rank gives the percentile
//!   `p` in `[0, 1)`; `p` picks the archetype band:
//!
//!   | p            | archetype                         |
//!   |--------------|-----------------------------------|
//!   | 0.00 .. 0.20 | `shack` (< 0.10), `house`         |
//!   | 0.20 .. 0.50 | `shop_row` (< 0.35), `apartment_block` |
//!   | 0.50 .. 0.78 | `office_tower`                    |
//!   | 0.78 .. 0.94 | `skyscraper`                      |
//!   | 0.94 .. 1.00 | `mega_tower`                      |
//!
//!   Functions of `STACK_THRESHOLD` bytes or more are stacked towers regardless of `p`.
//! * `t = (ln(size) - ln(minSize)) / max(ln(maxSize) - ln(minSize), 1e-6)` in `[0, 1]` scales the
//!   height: `y_scale = complexity * (0.85 + 0.30 * t)`, where `complexity` runs from 0.75 for tiny
//!   binaries to 1.40 for huge ones (average of the code-size and function-count positions).
//!
//! Everything is integer arithmetic (`log2_micro` replaces `ln`; `t` is a ratio of logarithms so
//! the base cancels), so the output is byte-identical on every platform.
use super::archetype::{self, Archetype};
use crate::manifest::BuildingManifest;
use crate::{FunctionRecord, FunctionRole};

/// Half-open percentile bands in units of 1/10000.
const SHACK_END: u64 = 1_000;
const HOUSE_END: u64 = 2_000;
const SHOP_END: u64 = 3_500;
const APARTMENT_END: u64 = 5_000;
const OFFICE_END: u64 = 7_800;
const SKYSCRAPER_END: u64 = 9_400;

/// Complexity range (permille): tiny binary .. massive binary.
const COMPLEXITY_MIN: u64 = 750;
const COMPLEXITY_MAX: u64 = 1_400;
/// Code size at which complexity starts / ends growing (bytes): 50 KiB .. 50 MiB.
const SIZE_LOW: u64 = 50 * 1024;
const SIZE_HIGH: u64 = 50 * 1024 * 1024;
/// Function count at which complexity starts / ends growing.
const COUNT_LOW: u64 = 100;
const COUNT_HIGH: u64 = 50_000;

/// `1_000_000 * log2(v)` (`0` for `v <= 1`), computed with integers only (bitwise squaring).
/// Monotonic and accurate to about 1e-6.
pub fn log2_micro(v: u64) -> u64 {
    if v <= 1 {
        return 0;
    }
    let k = 63 - u64::from(v.leading_zeros());
    // Mantissa in [1, 2) as Q63.
    let mut x: u128 = u128::from(v) << (63 - k);
    let mut frac: u64 = 0;
    for _ in 0..24 {
        x = (x * x) >> 63;
        frac <<= 1;
        if x >= 1u128 << 64 {
            frac |= 1;
            x >>= 1;
        }
    }
    k * 1_000_000 + ((u128::from(frac) * 1_000_000) >> 24) as u64
}

/// Where `v` sits between `low` and `high` on a log scale, in permille, clamped to 0..=1000.
fn log_position(v: u64, low: u64, high: u64) -> u64 {
    let (lv, ll, lh) = (log2_micro(v), log2_micro(low), log2_micro(high));
    if lv <= ll {
        return 0;
    }
    ((lv - ll) * 1_000 / (lh - ll).max(1)).min(1_000)
}

/// Height / archetype decision for one regular function.
#[derive(Debug, Clone, PartialEq)]
pub struct FunctionPlan {
    pub archetype: Archetype,
    /// Vertical scale (1.0 for stacks, which use fixed pieces).
    pub y_scale: f64,
}

/// Binary-wide complexity factor in permille (750..=1400).
pub fn complexity_permille(total_code_bytes: u64, function_count: u64) -> u64 {
    let by_size = log_position(total_code_bytes, SIZE_LOW, SIZE_HIGH);
    let by_count = log_position(function_count, COUNT_LOW, COUNT_HIGH);
    let u = (by_size + by_count) / 2;
    COMPLEXITY_MIN + (COMPLEXITY_MAX - COMPLEXITY_MIN) * u / 1_000
}

/// Plans for the functions whose effective role is `Function`; `None` entries for other roles.
/// Indexed like `functions`. O(N log N).
pub fn plan(
    functions: &[FunctionRecord],
    roles: &[FunctionRole],
    manifest: &BuildingManifest,
) -> Vec<Option<FunctionPlan>> {
    let mut out: Vec<Option<FunctionPlan>> = vec![None; functions.len()];
    let mut regular: Vec<usize> =
        (0..functions.len()).filter(|&i| roles.get(i) == Some(&FunctionRole::Function)).collect();
    if regular.is_empty() {
        return out;
    }
    regular.sort_by_key(|&i| (functions[i].size, functions[i].addr, i));
    let n = regular.len() as u64;
    let min_size = functions[regular[0]].size.max(1);
    let max_size = functions[regular[regular.len() - 1]].size.max(1);
    let (lmin, lmax) = (log2_micro(min_size), log2_micro(max_size));
    let range = (lmax - lmin).max(1);
    let total_code: u64 = functions.iter().fold(0u64, |a, f| a.saturating_add(f.size));
    let complexity = complexity_permille(total_code, functions.len() as u64);

    for (rank, &i) in regular.iter().enumerate() {
        let size = functions[i].size;
        let p = (2 * rank as u64 + 1) * 5_000 / n; // 0..=9999, mid-rank
        let t_micro = ((log2_micro(size.max(1)).saturating_sub(lmin)) * 1_000_000 / range).min(1_000_000);
        let band = if p < SHACK_END {
            0
        } else if p < HOUSE_END {
            1
        } else if p < SHOP_END {
            2
        } else if p < APARTMENT_END {
            3
        } else if p < OFFICE_END {
            4
        } else if p < SKYSCRAPER_END {
            5
        } else {
            6
        };
        let stacked = size >= super::STACK_THRESHOLD;
        let archetype = if stacked {
            Archetype::Stack
        } else {
            match archetype::ladder_id(manifest, band) {
                Some(id) => Archetype::Id(id.to_string()),
                None => continue,
            }
        };
        let y_scale = if stacked {
            1.0
        } else {
            let s_milli = 850 + 300 * t_micro / 1_000_000;
            (complexity * s_milli / 1_000) as f64 / 1_000.0
        };
        out[i] = Some(FunctionPlan { archetype, y_scale });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DiscoverySource;

    fn manifest() -> BuildingManifest {
        BuildingManifest::from_json(include_str!("../../../../assets/buildings/manifest.json")).unwrap()
    }

    fn rec(i: u64, size: u64) -> FunctionRecord {
        FunctionRecord {
            addr: 0x1000 + i * 0x100,
            size,
            raw_name: format!("f{i}"),
            demangled_name: format!("f{i}"),
            section_index: 0,
            role: FunctionRole::Function,
            entropy: 4.0,
            source: DiscoverySource::Symbol,
        }
    }

    #[test]
    fn log2_micro_matches_floating_point() {
        for v in [2u64, 3, 5, 10, 100, 1_000, 65_535, 1 << 20, 123_456_789, u64::MAX / 3] {
            let want = (v as f64).log2() * 1e6;
            let got = log2_micro(v) as f64;
            assert!((want - got).abs() < 5.0, "v={v} want={want} got={got}");
        }
        assert_eq!(log2_micro(0), 0);
        assert_eq!(log2_micro(1), 0);
        assert_eq!(log2_micro(1 << 40), 40_000_000);
    }

    #[test]
    fn log2_micro_is_monotonic() {
        let mut last = 0;
        for v in 1..5_000u64 {
            let l = log2_micro(v);
            assert!(l >= last);
            last = l;
        }
    }

    #[test]
    fn complexity_range() {
        assert_eq!(complexity_permille(1, 1), 750);
        assert_eq!(complexity_permille(u64::MAX, u64::MAX), 1_400);
        let mid = complexity_permille(1 << 20, 3_000);
        assert!(mid > 750 && mid < 1_400);
    }

    #[test]
    fn every_distribution_gets_the_same_shape() {
        let m = manifest();
        // Tiny and huge binaries, linear and exponential size curves.
        for scale in [1u64, 1_000] {
            for exp in [false, true] {
                let fs: Vec<FunctionRecord> = (0..1_000u64)
                    .map(|i| {
                        let size = if exp { 16 + (i * i * i) / 50 * scale } else { 16 + i * scale };
                        // Stay below the stack threshold so every function uses the ladder.
                        rec(i, size.min(200_000 + i))
                    })
                    .collect();
                let roles = vec![FunctionRole::Function; fs.len()];
                let plans = plan(&fs, &roles, &m);
                let count = |id: &str| {
                    plans.iter().flatten().filter(|p| p.archetype == Archetype::Id(id.into())).count()
                };
                assert_eq!(count("shack"), 100, "scale={scale} exp={exp}");
                assert_eq!(count("house"), 100);
                assert_eq!(count("shop_row"), 150);
                assert_eq!(count("apartment_block"), 150);
                assert_eq!(count("office_tower"), 280);
                assert_eq!(count("skyscraper"), 160);
                assert_eq!(count("mega_tower"), 60);
            }
        }
    }

    #[test]
    fn towers_tower_over_houses() {
        let m = manifest();
        let fs: Vec<FunctionRecord> = (0..500u64).map(|i| rec(i, 16 + i * 40)).collect();
        let roles = vec![FunctionRole::Function; fs.len()];
        let plans = plan(&fs, &roles, &m);
        let height = |i: usize| {
            let p = plans[i].as_ref().unwrap();
            let Archetype::Id(id) = &p.archetype else { panic!("stack") };
            m.asset(id).unwrap().native_height * p.y_scale
        };
        let house = height(60); // p ~ 0.12 -> house
        let sky = height(450); // p ~ 0.90 -> skyscraper
        let mega = height(499);
        assert!(sky / house >= 4.0, "skyscraper {sky} vs house {house}");
        assert!(mega / house >= 4.0 && mega / house <= 12.0, "mega {mega} vs house {house}");
        assert!(plans[0].as_ref().unwrap().y_scale >= 0.6);
        assert!(plans[499].as_ref().unwrap().y_scale <= 1.65);
    }

    #[test]
    fn non_regular_roles_are_skipped_and_ranks_ignore_them() {
        let m = manifest();
        let fs: Vec<FunctionRecord> = (0..10u64).map(|i| rec(i, 100 + i)).collect();
        let mut roles = vec![FunctionRole::Function; 10];
        roles[0] = FunctionRole::Entry;
        roles[3] = FunctionRole::Ruin;
        let plans = plan(&fs, &roles, &m);
        assert!(plans[0].is_none() && plans[3].is_none());
        assert_eq!(plans.iter().flatten().count(), 8);
    }

    #[test]
    fn stacks_for_huge_functions() {
        let m = manifest();
        let fs = vec![rec(0, 100), rec(1, 300_000), rec(2, 50)];
        let roles = vec![FunctionRole::Function; 3];
        let plans = plan(&fs, &roles, &m);
        assert_eq!(plans[1].as_ref().unwrap().archetype, Archetype::Stack);
        assert_eq!(plans[1].as_ref().unwrap().y_scale, 1.0);
    }
}
