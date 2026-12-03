//! Halloween prop placement. Props are selected from the Props_Manifest by `name`; a prop missing
//! from the manifest is skipped silently.
//!
//! Rules (all in whole millimeters, see `grid.rs`):
//! * `prop_streetlamp`: both sides of every Avenue, every `LAMP_SPACING` along it, `LAMP_INSET` from the edge.
//! * `prop_iron_fence`: ring `FENCE_INSET` inside the edge of every special District, one fence per
//!   footprint width.
//! * `prop_pumpkin`: up to 4 around every `landmark_clocktower` / `gate` (building cell corners).
//! * `prop_tombstone` + `prop_wisp`: next to every ruin; `prop_wisp` next to every building with
//!   entropy >= 7.0.
//! * `prop_dead_tree`: in unused trailing grid cells and in District margins (corners and every
//!   `TREE_SPACING` along the sides).
//!
//! Props next to a building stand in the free band between its footprint and the cell border, so
//! they can never touch another cell's building or props. Every candidate position is checked
//! against the building footprint and the props already placed in the same cell. Rotations are
//! multiples of 90 degrees, chosen by a fixed-seed integer hash (no trigonometry, no RNG).
use super::grid::{mix, mm_ceil, to_m, Box2, Mm};
use super::{PropInstance, Vec3, quantize};
use crate::manifest::PropsManifest;
use std::f64::consts::FRAC_PI_2;

/// Fixed seed for all pseudo-random prop variation.
pub const PROP_SEED: u64 = 0x006D_656D_6369_7479_u64;
/// Distance between streetlamps along an Avenue (mm).
pub const LAMP_SPACING: Mm = 16_000;
/// Lamp center distance from the Avenue edge (mm).
pub const LAMP_INSET: Mm = 1_500;
/// Fence center line distance inside the District edge (mm).
pub const FENCE_INSET: Mm = 1_000;
/// Margin tree center distance inside the District edge (mm).
pub const TREE_INSET: Mm = 3_500;
/// Distance between margin trees along a side (mm).
pub const TREE_SPACING: Mm = 30_000;
/// Minimum gap between a prop and a building or cell border (mm).
const CLEAR: Mm = 50;

#[derive(Debug, Clone)]
pub struct Spec {
    pub name: String,
    pub w: Mm,
    pub d: Mm,
}

impl Spec {
    /// Footprint after a rotation of `rot * 90` degrees.
    fn dims(&self, rot: u8) -> (Mm, Mm) {
        if rot & 1 == 1 {
            (self.d, self.w)
        } else {
            (self.w, self.d)
        }
    }

    fn instance(&self, cx: Mm, cz: Mm, rot: u8) -> PropInstance {
        PropInstance {
            name: self.name.clone(),
            pos: Vec3 { x: to_m(cx), y: 0.0, z: to_m(cz) },
            rot_y: quantize(f64::from(rot & 3) * FRAC_PI_2),
        }
    }
}

/// The props the engine places, looked up by name.
#[derive(Debug, Clone, Default)]
pub struct PropSpecs {
    pub lamp: Option<Spec>,
    pub fence: Option<Spec>,
    pub pumpkin: Option<Spec>,
    pub tree: Option<Spec>,
    pub tombstone: Option<Spec>,
    pub wisp: Option<Spec>,
}

impl PropSpecs {
    pub fn from_manifest(pm: &PropsManifest) -> Self {
        let get = |name: &str| {
            pm.prop(name).map(|p| Spec {
                name: name.to_string(),
                w: mm_ceil(p.footprint[0]),
                d: mm_ceil(p.footprint[1]),
            })
        };
        PropSpecs {
            lamp: get("prop_streetlamp"),
            fence: get("prop_iron_fence"),
            pumpkin: get("prop_pumpkin"),
            tree: get("prop_dead_tree"),
            tombstone: get("prop_tombstone"),
            wisp: get("prop_wisp"),
        }
    }
}

/// Which props a building needs next to it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Needs {
    /// 4 pumpkins (clocktower, gate).
    pub pumpkins: bool,
    /// Tombstone + wisp (ruin).
    pub ruin: bool,
    /// Wisp (entropy >= High_Entropy_Threshold).
    pub wisp: bool,
}

/// Slot `i` (0..4 corners, 4..8 edge middles) center in the free band around `bld` inside `cell`.
fn slot_center(cell: &Box2, bld: &Box2, i: usize) -> (Mm, Mm) {
    const SIDES: [(i8, i8); 8] = [(-1, -1), (1, -1), (1, 1), (-1, 1), (1, 0), (0, 1), (-1, 0), (0, -1)];
    let (sx, sz) = SIDES[i];
    let x = match sx {
        1 => (bld.x1 + cell.x1) / 2,
        -1 => (cell.x0 + bld.x0) / 2,
        _ => (bld.x0 + bld.x1) / 2,
    };
    let z = match sz {
        1 => (bld.z1 + cell.z1) / 2,
        -1 => (cell.z0 + bld.z0) / 2,
        _ => (bld.z0 + bld.z1) / 2,
    };
    (x, z)
}

/// Try to put `spec` in a free slot, scanning the corners starting at `first`, then the edge middles.
fn try_place(
    spec: &Spec,
    cell: &Box2,
    bld: &Box2,
    placed: &mut Vec<Box2>,
    first: usize,
    rot0: u8,
    out: &mut Vec<PropInstance>,
) -> bool {
    let inner = Box2 { x0: cell.x0 + CLEAR, z0: cell.z0 + CLEAR, x1: cell.x1 - CLEAR, z1: cell.z1 - CLEAR };
    let keep_out = bld.grow(CLEAR);
    let order = (0..4).map(|k| (first + k) % 4).chain(4..8);
    for slot in order {
        let (cx, cz) = slot_center(cell, bld, slot);
        for r in [rot0 & 3, (rot0 + 1) & 3] {
            let (w, d) = spec.dims(r);
            let b = Box2::around(cx, cz, w, d);
            if inner.contains(&b) && !b.overlaps(&keep_out) && !placed.iter().any(|p| p.grow(CLEAR / 2).overlaps(&b)) {
                placed.push(b);
                out.push(spec.instance(cx, cz, r));
                return true;
            }
        }
    }
    false
}

/// Props adjacent to one building. `key` identifies the building (function index or address) for the hash.
pub fn place_around(specs: &PropSpecs, cell: &Box2, bld: &Box2, needs: Needs, key: u64, out: &mut Vec<PropInstance>) {
    let mut placed: Vec<Box2> = Vec::new();
    let h = mix(PROP_SEED, key, 1);
    if needs.pumpkins {
        if let Some(sp) = &specs.pumpkin {
            for i in 0..4 {
                let rot = (mix(PROP_SEED, key, 10 + i as u64) % 4) as u8;
                try_place(sp, cell, bld, &mut placed, i, rot, out);
            }
        }
    }
    if needs.ruin {
        if let Some(sp) = &specs.tombstone {
            try_place(sp, cell, bld, &mut placed, (h % 4) as usize, ((h >> 8) % 4) as u8, out);
        }
    }
    if needs.ruin || needs.wisp {
        if let Some(sp) = &specs.wisp {
            try_place(sp, cell, bld, &mut placed, ((h >> 16) % 4 + 2) as usize % 4, ((h >> 24) % 4) as u8, out);
        }
    }
}

/// A dead tree centered in an unused grid cell (skipped if it does not fit).
pub fn tree_in_cell(specs: &PropSpecs, cell: &Box2, key: u64, out: &mut Vec<PropInstance>) {
    let Some(sp) = &specs.tree else { return };
    let (cx, cz) = ((cell.x0 + cell.x1) / 2, (cell.z0 + cell.z1) / 2);
    let inner = Box2 { x0: cell.x0 + CLEAR, z0: cell.z0 + CLEAR, x1: cell.x1 - CLEAR, z1: cell.z1 - CLEAR };
    let rot0 = (mix(PROP_SEED, key, 20) % 4) as u8;
    for r in [rot0, (rot0 + 1) & 3] {
        let (w, d) = sp.dims(r);
        if inner.contains(&Box2::around(cx, cz, w, d)) {
            out.push(sp.instance(cx, cz, r));
            return;
        }
    }
}

/// Dead trees in the District margin: four corners plus one every `TREE_SPACING` along each side.
pub fn margin_trees(specs: &PropSpecs, rect: &Box2, key: u64, out: &mut Vec<PropInstance>) {
    let Some(sp) = &specs.tree else { return };
    let (x0, x1) = (rect.x0 + TREE_INSET, rect.x1 - TREE_INSET);
    let (z0, z1) = (rect.z0 + TREE_INSET, rect.z1 - TREE_INSET);
    if x1 <= x0 || z1 <= z0 {
        return;
    }
    let rot = |n: u64| (mix(PROP_SEED, key, 30 + n) % 4) as u8;
    let mut n = 0u64;
    let mut put = |x: Mm, z: Mm, out: &mut Vec<PropInstance>| {
        out.push(sp.instance(x, z, rot(n)));
        n += 1;
    };
    for (x, z) in [(x0, z0), (x1, z0), (x1, z1), (x0, z1)] {
        put(x, z, out);
    }
    let half = TREE_SPACING / 2;
    let mut x = x0 + TREE_SPACING;
    while x1 - x >= half {
        put(x, z0, out);
        put(x, z1, out);
        x += TREE_SPACING;
    }
    let mut z = z0 + TREE_SPACING;
    while z1 - z >= half {
        put(x0, z, out);
        put(x1, z, out);
        z += TREE_SPACING;
    }
}

/// Iron fence ring along the perimeter of a special District.
pub fn fence_ring(specs: &PropSpecs, rect: &Box2, out: &mut Vec<PropInstance>) {
    let Some(sp) = &specs.fence else { return };
    if sp.w <= 0 {
        return;
    }
    // Horizontal runs (top, bottom): full width between the insets.
    let (x0, x1) = (rect.x0 + FENCE_INSET, rect.x1 - FENCE_INSET);
    let n = (x1 - x0) / sp.w;
    if n > 0 {
        let start = x0 + ((x1 - x0) - n * sp.w) / 2 + sp.w / 2;
        for k in 0..n {
            let x = start + k * sp.w;
            out.push(sp.instance(x, rect.z0 + FENCE_INSET, 0));
            out.push(sp.instance(x, rect.z1 - FENCE_INSET, 0));
        }
    }
    // Vertical runs (left, right): rotated 90 degrees, kept clear of the horizontal runs' corners.
    let (z0, z1) = (rect.z0 + FENCE_INSET + sp.d, rect.z1 - FENCE_INSET - sp.d);
    let n = (z1 - z0) / sp.w;
    if n > 0 {
        let start = z0 + ((z1 - z0) - n * sp.w) / 2 + sp.w / 2;
        for k in 0..n {
            let z = start + k * sp.w;
            out.push(sp.instance(rect.x0 + FENCE_INSET, z, 1));
            out.push(sp.instance(rect.x1 - FENCE_INSET, z, 3));
        }
    }
}

/// Streetlamps on both long sides of one Avenue strip. `vertical` strips run along Z.
pub fn avenue_lamps(specs: &PropSpecs, strip: &Box2, vertical: bool, out: &mut Vec<PropInstance>) {
    let Some(sp) = &specs.lamp else { return };
    if vertical {
        let n = strip.depth() / LAMP_SPACING;
        for k in 0..n {
            let z = strip.z0 + k * LAMP_SPACING + LAMP_SPACING / 2;
            out.push(sp.instance(strip.x0 + LAMP_INSET, z, 0));
            out.push(sp.instance(strip.x1 - LAMP_INSET, z, 2));
        }
    } else {
        let n = strip.width() / LAMP_SPACING;
        for k in 0..n {
            let x = strip.x0 + k * LAMP_SPACING + LAMP_SPACING / 2;
            out.push(sp.instance(x, strip.z0 + LAMP_INSET, 1));
            out.push(sp.instance(x, strip.z1 - LAMP_INSET, 3));
        }
    }
}
