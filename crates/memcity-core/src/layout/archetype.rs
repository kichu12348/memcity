//! Archetype mapping: role + size -> Building_Manifest asset id (or a stacked building).
//!
//! Size-bucket bounds come from the manifest (`sizeRangeBytes` of role `function` assets). Only
//! `STACK_THRESHOLD` and `RUIN_SIZE_THRESHOLD` are constants; a `null` upper bound (mega_tower) is
//! treated as `STACK_THRESHOLD`.
use super::{RUIN_SIZE_THRESHOLD, STACK_THRESHOLD};
use crate::manifest::BuildingManifest;
use crate::FunctionRole;

/// Result of archetype selection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Archetype {
    /// A single-piece building with this manifest asset id.
    Id(String),
    /// A stacked building (`tier_base` + N x `tier_mid` + `tier_roof`).
    Stack,
}

/// Effective `[min, max)` of a size bucket (`max = None` means up to `STACK_THRESHOLD`).
fn bucket(range: (u64, Option<u64>)) -> (u64, u64) {
    (range.0, range.1.unwrap_or(STACK_THRESHOLD))
}

/// Asset id of the role-`function` bucket containing `size` (`size < STACK_THRESHOLD`).
///
/// If the manifest has a hole, falls back to the bucket with the greatest lower bound that is not
/// above `size`, else to the bucket with the smallest lower bound. `None` only when the manifest
/// has no sized role-`function` assets.
pub fn function_bucket(manifest: &BuildingManifest, size: u64) -> Option<&str> {
    let mut best_below: Option<(u64, &str)> = None;
    let mut lowest: Option<(u64, &str)> = None;
    for a in manifest.assets.iter().filter(|a| a.role == "function") {
        let Some(range) = a.size_range_bytes else { continue };
        let (min, max) = bucket(range);
        if size >= min && size < max {
            return Some(&a.id);
        }
        if min <= size && best_below.map_or(true, |(m, _)| min > m) {
            best_below = Some((min, &a.id));
        }
        if lowest.map_or(true, |(m, _)| min < m) {
            lowest = Some((min, &a.id));
        }
    }
    best_below.or(lowest).map(|(_, id)| id)
}

/// Archetype for a function of `role` and `size` bytes.
///
/// * entry -> `landmark_clocktower`, export -> `gate`
/// * ruin -> `ruin_small` below 1024 bytes, else `ruin_tall`
/// * function below 262144 -> manifest size bucket; at or above -> [`Archetype::Stack`]
///
/// `None` when the manifest lacks the needed asset.
pub fn archetype_for(role: FunctionRole, size: u64, manifest: &BuildingManifest) -> Option<Archetype> {
    let fixed = |id: &str| manifest.asset(id).map(|a| Archetype::Id(a.id.clone()));
    match role {
        FunctionRole::Entry => fixed("landmark_clocktower"),
        FunctionRole::Export => fixed("gate"),
        FunctionRole::Ruin => {
            if size < RUIN_SIZE_THRESHOLD {
                fixed("ruin_small")
            } else {
                fixed("ruin_tall")
            }
        }
        FunctionRole::Function => {
            if size >= STACK_THRESHOLD {
                Some(Archetype::Stack)
            } else {
                function_bucket(manifest, size).map(|id| Archetype::Id(id.to_string()))
            }
        }
    }
}

/// `(width, depth)` footprint of an asset in meters.
pub fn footprint(manifest: &BuildingManifest, id: &str) -> Option<(f64, f64)> {
    manifest.asset(id).map(|a| (a.bbox.width, a.bbox.depth))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest() -> BuildingManifest {
        BuildingManifest::from_json(include_str!("../../../../assets/buildings/manifest.json")).unwrap()
    }

    #[test]
    fn boundaries() {
        let m = manifest();
        let id = |s| function_bucket(&m, s).unwrap().to_string();
        assert_eq!(id(0), "shack");
        assert_eq!(id(63), "shack");
        assert_eq!(id(64), "house");
        assert_eq!(id(255), "house");
        assert_eq!(id(256), "shop_row");
        assert_eq!(id(1023), "shop_row");
        assert_eq!(id(1024), "apartment_block");
        assert_eq!(id(4095), "apartment_block");
        assert_eq!(id(4096), "office_tower");
        assert_eq!(id(16383), "office_tower");
        assert_eq!(id(16384), "skyscraper");
        assert_eq!(id(65535), "skyscraper");
        assert_eq!(id(65536), "mega_tower");
        assert_eq!(id(262_143), "mega_tower");
        assert_eq!(archetype_for(FunctionRole::Function, 262_144, &m), Some(Archetype::Stack));
    }
}
