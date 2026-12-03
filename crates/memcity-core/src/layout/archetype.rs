//! Archetype mapping: role -> Building_Manifest asset id (or a stacked building).
//!
//! Landmarks, gates and ruins are fixed by role. Regular functions get their archetype from the
//! binary's own size distribution (see `skyline.rs`), not from fixed byte buckets. Only
//! `STACK_THRESHOLD` and `RUIN_SIZE_THRESHOLD` are constants.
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

/// Function archetypes from smallest to tallest. Each skyline band picks from this ladder.
pub const LADDER: [&str; 7] =
    ["shack", "house", "shop_row", "apartment_block", "office_tower", "skyscraper", "mega_tower"];

/// The ladder rung at `index`, or the nearest rung the manifest actually has.
/// `None` only when the manifest has no ladder asset at all.
pub fn ladder_id(manifest: &BuildingManifest, index: usize) -> Option<&'static str> {
    let index = index.min(LADDER.len() - 1);
    (0..LADDER.len())
        .flat_map(|d| [index.checked_sub(d), Some(index + d)])
        .flatten()
        .filter(|&i| i < LADDER.len())
        .map(|i| LADDER[i])
        .find(|id| manifest.asset(id).is_some())
}

/// Archetype for a role that does not depend on the size distribution.
///
/// * entry -> `landmark_clocktower`, export -> `gate`
/// * ruin -> `ruin_small` below 1024 bytes, else `ruin_tall`
/// * function with `size >= STACK_THRESHOLD` -> [`Archetype::Stack`]
///
/// `None` for any other function (the skyline decides) or when the manifest lacks the asset.
pub fn fixed_for(role: FunctionRole, size: u64, manifest: &BuildingManifest) -> Option<Archetype> {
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
        FunctionRole::Function if size >= STACK_THRESHOLD => Some(Archetype::Stack),
        FunctionRole::Function => None,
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
    fn ladder_resolves_every_rung() {
        let m = manifest();
        for (i, id) in LADDER.iter().enumerate() {
            assert_eq!(ladder_id(&m, i), Some(*id));
        }
        assert_eq!(ladder_id(&m, 99), Some("mega_tower"));
    }

    #[test]
    fn ladder_falls_back_to_the_nearest_rung() {
        let mut m = manifest();
        m.assets.retain(|a| a.id != "skyscraper");
        assert_eq!(ladder_id(&m, 5), Some("office_tower"));
        m.assets.retain(|a| a.id != "office_tower" && a.id != "mega_tower");
        assert_eq!(ladder_id(&m, 6), Some("apartment_block"));
    }

    #[test]
    fn fixed_roles() {
        let m = manifest();
        let id = |s: &str| Some(Archetype::Id(s.to_string()));
        assert_eq!(fixed_for(FunctionRole::Entry, 5, &m), id("landmark_clocktower"));
        assert_eq!(fixed_for(FunctionRole::Export, 5, &m), id("gate"));
        assert_eq!(fixed_for(FunctionRole::Ruin, 1023, &m), id("ruin_small"));
        assert_eq!(fixed_for(FunctionRole::Ruin, 1024, &m), id("ruin_tall"));
        assert_eq!(fixed_for(FunctionRole::Function, 262_144, &m), Some(Archetype::Stack));
        assert_eq!(fixed_for(FunctionRole::Function, 262_143, &m), None);
    }
}
