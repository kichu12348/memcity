//! Integer-millimeter geometry and the row-major building grid.
//!
//! The whole engine computes in whole millimeters (`Mm`, `i64`) and converts to meters only when
//! writing output (`to_m`), so every output number is exactly a multiple of 0.001 and results are
//! identical on every platform. Footprints are rounded up (`mm_ceil`) so engine checks are
//! conservative with respect to the real manifest dimensions.
use crate::FunctionRole;

pub type Mm = i64;

/// Free band kept on each side of the largest footprint inside a cell (mm). Props live in this band.
pub const CELL_PAD: Mm = 1_500;

pub fn mm(v: f64) -> Mm {
    (v * 1000.0).round() as i64
}

/// Round a manifest dimension up to whole millimeters (tolerating float noise like 700.0000000001).
pub fn mm_ceil(v: f64) -> Mm {
    (v * 1000.0 - 1e-6).ceil() as i64
}

pub fn to_m(v: Mm) -> f64 {
    v as f64 / 1000.0
}

/// Integer `ceil(sqrt(n))`.
pub fn ceil_sqrt(n: u64) -> u64 {
    let mut c = (n as f64).sqrt() as u64;
    while c.saturating_mul(c) < n {
        c += 1;
    }
    while c > 0 && (c - 1).saturating_mul(c - 1) >= n {
        c -= 1;
    }
    c
}

/// Splitmix64-style integer hash for fixed-seed pseudo-random variation.
pub fn mix(seed: u64, a: u64, b: u64) -> u64 {
    let mut z = seed ^ a.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ b.wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Axis-aligned ground box `[x0, x1] x [z0, z1]` in millimeters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Box2 {
    pub x0: Mm,
    pub z0: Mm,
    pub x1: Mm,
    pub z1: Mm,
}

impl Box2 {
    pub fn new(x0: Mm, z0: Mm, w: Mm, d: Mm) -> Self {
        Box2 { x0, z0, x1: x0 + w, z1: z0 + d }
    }

    /// Box of size `w` x `d` around `(cx, cz)`; half sizes are rounded up.
    pub fn around(cx: Mm, cz: Mm, w: Mm, d: Mm) -> Self {
        let (hw, hd) = ((w + 1) / 2, (d + 1) / 2);
        Box2 { x0: cx - hw, z0: cz - hd, x1: cx + hw, z1: cz + hd }
    }

    pub fn width(&self) -> Mm {
        self.x1 - self.x0
    }

    pub fn depth(&self) -> Mm {
        self.z1 - self.z0
    }

    /// Positive-area intersection.
    pub fn overlaps(&self, o: &Box2) -> bool {
        self.x0 < o.x1 && o.x0 < self.x1 && self.z0 < o.z1 && o.z0 < self.z1
    }

    pub fn contains(&self, inner: &Box2) -> bool {
        inner.x0 >= self.x0 && inner.x1 <= self.x1 && inner.z0 >= self.z0 && inner.z1 <= self.z1
    }

    pub fn grow(&self, by: Mm) -> Box2 {
        Box2 { x0: self.x0 - by, z0: self.z0 - by, x1: self.x1 + by, z1: self.z1 + by }
    }
}

/// How an item is drawn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ItemKind {
    /// Single-piece building with this manifest asset id.
    Single(String),
    Stack { n_mid: u32 },
    Sign,
}

/// One thing placed in a grid cell: a function building, a stack, or a sign.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub func_index: Option<usize>,
    pub string_index: Option<usize>,
    pub kind: ItemKind,
    /// Footprint width / depth (mm, rounded up).
    pub fw: Mm,
    pub fd: Mm,
    pub lit: f64,
    pub role: Option<FunctionRole>,
    pub entropy: f64,
}

/// Row-major grid: `cols` columns, `rows` rows of `cell_w` x `cell_d` cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GridSpec {
    pub n: usize,
    pub cols: usize,
    pub rows: usize,
    pub cell_w: Mm,
    pub cell_d: Mm,
}

impl GridSpec {
    /// Near-square grid for `n >= 1` items; cells fit the largest footprint plus `CELL_PAD` on every side.
    pub fn new(items: &[Item]) -> Self {
        let n = items.len().max(1);
        let max_w = items.iter().map(|i| i.fw).max().unwrap_or(0);
        let max_d = items.iter().map(|i| i.fd).max().unwrap_or(0);
        let cols = (ceil_sqrt(n as u64) as usize).max(1);
        let rows = n.div_ceil(cols);
        GridSpec { n, cols, rows, cell_w: max_w + 2 * CELL_PAD, cell_d: max_d + 2 * CELL_PAD }
    }

    pub fn content_w(&self) -> Mm {
        self.cols as Mm * self.cell_w
    }

    pub fn content_d(&self) -> Mm {
        self.rows as Mm * self.cell_d
    }

    /// Cell `index` (row-major) of a grid whose top-left corner is `(ox, oz)`.
    pub fn cell(&self, index: usize, ox: Mm, oz: Mm) -> Box2 {
        let (col, row) = ((index % self.cols) as Mm, (index / self.cols) as Mm);
        Box2::new(ox + col * self.cell_w, oz + row * self.cell_d, self.cell_w, self.cell_d)
    }

    /// Center of a cell (footprints are centered here).
    pub fn center(cell: &Box2) -> (Mm, Mm) {
        (cell.x0 + cell.width() / 2, cell.z0 + cell.depth() / 2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ceil_sqrt_exact() {
        for n in 0..2000u64 {
            let c = ceil_sqrt(n);
            assert!(c * c >= n && (c == 0 || (c - 1) * (c - 1) < n), "n={n} c={c}");
        }
    }

    #[test]
    fn mm_ceil_tolerates_noise() {
        assert_eq!(mm_ceil(0.7), 700);
        assert_eq!(mm_ceil(0.453797), 454);
        assert_eq!(mm_ceil(4.0), 4000);
    }

    #[test]
    fn box_overlap_is_strict() {
        let a = Box2::new(0, 0, 10, 10);
        assert!(!a.overlaps(&Box2::new(10, 0, 5, 5)));
        assert!(a.overlaps(&Box2::new(9, 9, 5, 5)));
    }
}
