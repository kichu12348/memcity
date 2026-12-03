//! Stacked buildings for functions of 262144 bytes or more.
//!
//! Piece k sits at `y = k * stackStep` (k = 0 `tier_base`, 1..=n_mid `tier_mid`, n_mid + 1 `tier_roof`),
//! every piece with y-scale 1.0. The roof stands on top, so the total height is
//! `(n_mid + 1) * stackStep + tier_roof.nativeHeight`.
use super::STACK_THRESHOLD;
use crate::manifest::BuildingManifest;

/// Total height in meters of a stack with `n_mid` mid pieces.
pub fn total_height(manifest: &BuildingManifest, n_mid: u32) -> Option<f64> {
    let roof = manifest.asset("tier_roof")?;
    Some((f64::from(n_mid) + 1.0) * manifest.stack_step + roof.native_height)
}

/// Smallest `n_mid` whose total height strictly exceeds the `mega_tower` nativeHeight.
/// Derived from the manifest (`stackStep`, `tier_roof`, `mega_tower`); `None` if those assets are missing.
pub fn base_n(manifest: &BuildingManifest) -> Option<u32> {
    let mega = manifest.asset("mega_tower")?.native_height;
    manifest.asset("tier_base")?;
    manifest.asset("tier_mid")?;
    if manifest.stack_step <= 0.0 {
        return None;
    }
    let mut n = 0u32;
    while total_height(manifest, n)? <= mega {
        n += 1;
        if n > 100_000 {
            return None;
        }
    }
    Some(n)
}

/// `floor(log2(size / STACK_THRESHOLD))` for `size >= STACK_THRESHOLD`, computed with integers.
pub fn doublings(size: u64) -> u32 {
    let q = size / STACK_THRESHOLD;
    if q == 0 {
        0
    } else {
        63 - q.leading_zeros()
    }
}

/// `n_mid = base_n + floor(log2(size / 262144))`.
pub fn n_mid(manifest: &BuildingManifest, size: u64) -> Option<u32> {
    Some(base_n(manifest)? + doublings(size))
}

/// Footprint `(width, depth)` of a stack: the largest of `tier_base`, `tier_mid` and `tier_roof`.
pub fn footprint(manifest: &BuildingManifest) -> Option<(f64, f64)> {
    let mut w = 0.0f64;
    let mut d = 0.0f64;
    for id in ["tier_base", "tier_mid", "tier_roof"] {
        let a = manifest.asset(id)?;
        w = w.max(a.bbox.width);
        d = d.max(a.bbox.depth);
    }
    Some((w, d))
}

/// One piece of a stacked building.
#[derive(Debug, Clone, PartialEq)]
pub struct StackPiece {
    /// Manifest asset id: `tier_base`, `tier_mid` or `tier_roof`.
    pub asset: &'static str,
    /// Height above the ground: `base_y + k * stackStep`, quantized to 0.001.
    pub y: f64,
    /// Always 1.0.
    pub y_scale: f64,
}

/// All `n_mid + 2` pieces of a stack whose base sits at height `base_y`: piece k (k = 0 base,
/// 1..=n_mid mid, n_mid + 1 roof) is at `base_y + k * stackStep`.
pub fn pieces(manifest: &BuildingManifest, base_y: f64, n_mid: u32) -> Vec<StackPiece> {
    let at = |k: u32| super::quantize(base_y + f64::from(k) * manifest.stack_step);
    let mut v = Vec::with_capacity(n_mid as usize + 2);
    v.push(StackPiece { asset: "tier_base", y: at(0), y_scale: 1.0 });
    for k in 1..=n_mid {
        v.push(StackPiece { asset: "tier_mid", y: at(k), y_scale: 1.0 });
    }
    v.push(StackPiece { asset: "tier_roof", y: at(n_mid + 1), y_scale: 1.0 });
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest() -> BuildingManifest {
        BuildingManifest::from_json(include_str!("../../../../assets/buildings/manifest.json")).unwrap()
    }

    #[test]
    fn base_n_exceeds_mega_tower() {
        let m = manifest();
        let n = base_n(&m).unwrap();
        assert!(total_height(&m, n).unwrap() > 36.0);
        assert!(n == 0 || total_height(&m, n - 1).unwrap() <= 36.0);
    }

    #[test]
    fn doublings_examples() {
        assert_eq!(doublings(262_144), 0);
        assert_eq!(doublings(524_287), 0);
        assert_eq!(doublings(524_288), 1);
        assert_eq!(doublings(1_048_576), 2);
    }
}
