//! Integer-millimeter geometry and the row-major building grid.
//!
//! The whole engine computes in whole millimeters (`Mm`, `i64`) and converts to meters only when
//! writing output (`to_m`), so every output number is exactly a multiple of 0.001 and results are
//! identical on every platform. Footprints are rounded up (`mm_ceil`) so engine checks are
//! conservative with respect to the real manifest dimensions.
use crate::FunctionRole;

pub type Mm = i64;

/// Free band kept on each side of the largest footprint inside a cell (mm). Props live in this band.
pub const CELL_PAD: Mm = 3_000;
/// Side of one road tile and width of every road corridor (mm). Everything road-related snaps to
/// this lattice.
pub const ROAD_TILE: Mm = 6_000;
/// A city block is this many lots wide and deep; a street follows every block.
pub const BLOCK_LOTS: usize = 4;
/// Every this many streets, one is an arterial (two tiles = 12 m wide).
pub const ARTERIAL_EVERY: usize = 3;

pub fn mm(v: f64) -> Mm {
    (v * 1000.0).round() as i64
}

/// Round a manifest dimension up to whole millimeters (tolerating float noise like 700.0000000001).
pub fn mm_ceil(v: f64) -> Mm {
    (v * 1000.0 - 1e-6).ceil() as i64
}

/// Round `v` up to a multiple of `unit` (`unit > 0`).
pub fn ceil_to(v: Mm, unit: Mm) -> Mm {
    (v + unit - 1).div_euclid(unit) * unit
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
    /// Zoning rank: higher ranks get the lots closest to the district center (downtown).
    pub rank: u64,
    /// Vertical scale of a single-piece function building (1.0 for everything else).
    pub y_scale: f64,
    pub role: Option<FunctionRole>,
    pub entropy: f64,
}

/// Planned grid of lots: `cols` x `rows` lots of `cell_w` x `cell_d` (multiples of 1.5 m), grouped
/// into blocks of `BLOCK_LOTS` x `BLOCK_LOTS` lots. A street runs after every block: a 6 m local
/// street, or a 12 m arterial for every `ARTERIAL_EVERY`-th street. Because a block is
/// `BLOCK_LOTS * cell` wide and cells are multiples of `ROAD_TILE / BLOCK_LOTS`, every street stays
/// on the 6 m road lattice whenever the grid origin is on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GridSpec {
    pub n: usize,
    pub cols: usize,
    pub rows: usize,
    pub cell_w: Mm,
    pub cell_d: Mm,
}

/// Total width of streets `1..=k`.
fn streets_before(k: usize) -> Mm {
    (k + k / ARTERIAL_EVERY) as Mm * ROAD_TILE
}

/// Width of the `g`-th (1-based) street.
pub fn street_width(g: usize) -> Mm {
    if g % ARTERIAL_EVERY == 0 {
        2 * ROAD_TILE
    } else {
        ROAD_TILE
    }
}

impl GridSpec {
    /// Near-square grid for `n >= 1` items; lots fit the largest footprint plus `CELL_PAD` on every side.
    pub fn new(items: &[Item]) -> Self {
        let n = items.len().max(1);
        let max_w = items.iter().map(|i| i.fw).max().unwrap_or(0);
        let max_d = items.iter().map(|i| i.fd).max().unwrap_or(0);
        let cols = (ceil_sqrt(n as u64) as usize).max(1);
        let rows = n.div_ceil(cols);
        let unit = ROAD_TILE / BLOCK_LOTS as Mm;
        GridSpec {
            n,
            cols,
            rows,
            cell_w: ceil_to(max_w + 2 * CELL_PAD, unit),
            cell_d: ceil_to(max_d + 2 * CELL_PAD, unit),
        }
    }

    /// Streets running along Z (between column blocks).
    pub fn avenues_x(&self) -> usize {
        self.cols.saturating_sub(1) / BLOCK_LOTS
    }

    /// Streets running along X (between row blocks).
    pub fn avenues_z(&self) -> usize {
        self.rows.saturating_sub(1) / BLOCK_LOTS
    }

    pub fn content_w(&self) -> Mm {
        self.cols as Mm * self.cell_w + streets_before(self.avenues_x())
    }

    pub fn content_d(&self) -> Mm {
        self.rows as Mm * self.cell_d + streets_before(self.avenues_z())
    }

    /// Left edge of the `g`-th (1-based) street along Z in a grid whose origin is `ox`.
    pub fn avenue_x(&self, ox: Mm, g: usize) -> Mm {
        ox + (g * BLOCK_LOTS) as Mm * self.cell_w + streets_before(g - 1)
    }

    /// Top edge of the `g`-th (1-based) street along X in a grid whose origin is `oz`.
    pub fn avenue_z(&self, oz: Mm, g: usize) -> Mm {
        oz + (g * BLOCK_LOTS) as Mm * self.cell_d + streets_before(g - 1)
    }

    /// Cell `index` (row-major) of a grid whose top-left corner is `(ox, oz)`.
    pub fn cell(&self, index: usize, ox: Mm, oz: Mm) -> Box2 {
        let (col, row) = (index % self.cols, index / self.cols);
        let x = ox + col as Mm * self.cell_w + streets_before(col / BLOCK_LOTS);
        let z = oz + row as Mm * self.cell_d + streets_before(row / BLOCK_LOTS);
        Box2::new(x, z, self.cell_w, self.cell_d)
    }

    /// Center of a cell (footprints are centered here).
    pub fn center(cell: &Box2) -> (Mm, Mm) {
        (cell.x0 + cell.width() / 2, cell.z0 + cell.depth() / 2)
    }

    /// All cell indices ordered from the center of the grid outwards (ties: row, then column).
    /// Lots near the center are downtown; the last cells are the outskirts.
    pub fn ring_order(&self) -> Vec<usize> {
        let total = self.cols * self.rows;
        let mut key: Vec<(i128, usize)> = (0..total)
            .map(|i| {
                let (col, row) = ((i % self.cols) as i128, (i / self.cols) as i128);
                let dx = (2 * col - (self.cols as i128 - 1)) * self.cell_w as i128;
                let dz = (2 * row - (self.rows as i128 - 1)) * self.cell_d as i128;
                (dx * dx + dz * dz, i)
            })
            .collect();
        key.sort_unstable();
        key.into_iter().map(|(_, i)| i).collect()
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

    fn item(fw: Mm) -> Item {
        Item {
            func_index: None,
            string_index: None,
            kind: ItemKind::Sign,
            fw,
            fd: fw,
            lit: 0.5,
            rank: 0,
            y_scale: 1.0,
            role: None,
            entropy: 0.0,
        }
    }

    #[test]
    fn streets_follow_every_block_and_every_third_is_an_arterial() {
        let items = vec![item(5_000); 400];
        let g = GridSpec::new(&items);
        assert_eq!((g.cols, g.rows), (20, 20));
        assert_eq!(g.cell_w, 12_000); // 5 m + 2 * 3 m, a multiple of 1.5 m
        assert_eq!((g.avenues_x(), g.avenues_z()), (4, 4));
        assert_eq!(street_width(1), ROAD_TILE);
        assert_eq!(street_width(3), 2 * ROAD_TILE);
        let ox = 12_000;
        for gi in 1..=4 {
            assert_eq!(g.avenue_x(ox, gi) % ROAD_TILE, 0, "street {gi} is on the lattice");
            assert_eq!(g.cell(gi * BLOCK_LOTS - 1, ox, 0).x1, g.avenue_x(ox, gi));
            assert_eq!(g.cell(gi * BLOCK_LOTS, ox, 0).x0, g.avenue_x(ox, gi) + street_width(gi));
        }
        assert_eq!(g.cell(19, ox, 0).x1, ox + g.content_w());
    }

    #[test]
    fn lots_that_are_not_a_multiple_of_the_lattice_still_keep_streets_on_it() {
        for fw in [1_200, 4_000, 7_000, 10_000, 13_000] {
            let g = GridSpec::new(&vec![item(fw); 300]);
            assert_eq!(g.cell_w % 1_500, 0);
            for gi in 1..=g.avenues_x() {
                assert_eq!(g.avenue_x(0, gi) % ROAD_TILE, 0, "fw={fw} street {gi}");
            }
        }
    }

    #[test]
    fn ring_order_starts_at_the_center_and_visits_every_cell_once() {
        let g = GridSpec::new(&vec![item(5_000); 49]);
        let ring = g.ring_order();
        assert_eq!(ring.len(), 49);
        assert_eq!(ring[0], 24); // middle of a 7 x 7 grid
        let mut sorted = ring.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, (0..49).collect::<Vec<_>>());
    }
    #[test]
    fn ceil_to_rounds_up() {
        assert_eq!(ceil_to(0, 6_000), 0);
        assert_eq!(ceil_to(1, 6_000), 6_000);
        assert_eq!(ceil_to(6_000, 6_000), 6_000);
        assert_eq!(ceil_to(6_001, 6_000), 12_000);
    }

    #[test]
    fn box_overlap_is_strict() {
        let a = Box2::new(0, 0, 10, 10);
        assert!(!a.overlaps(&Box2::new(10, 0, 5, 5)));
        assert!(a.overlaps(&Box2::new(9, 9, 5, 5)));
    }
}
