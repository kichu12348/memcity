//! District sizing, tint and placement.
//!
//! * One District per Section that has at least one function or string.
//! * Base side = `BASE_SIDE_PER_LOG2 * log2(section byte size)` (at least `MIN_DISTRICT_SIDE`), enlarged
//!   so the grid plus `DISTRICT_MARGIN` on every side fits.
//! * Districts are ordered by ascending Section virtual address and packed left to right into rows
//!   ("shelves") in that order. Neighbors in a row and consecutive rows are separated by an Avenue of
//!   fixed width `AVENUE_WIDTH` (12 m: room for a streetlamp on each side).
use super::grid::{ceil_sqrt, Box2, GridSpec, Item, Mm};
use crate::SectionType;

/// Avenue width in meters.
pub const AVENUE_WIDTH: f64 = 12.0;
/// Avenue width in millimeters.
pub const AVENUE_WIDTH_MM: Mm = 12_000;
/// Free margin between a District edge and its grid (mm). Fences and margin trees stand here.
pub const DISTRICT_MARGIN: Mm = 6_000;
/// Smallest District side (mm).
pub const MIN_DISTRICT_SIDE: Mm = 24_000;
/// District base side added per unit of log2(section bytes) (mm).
pub const BASE_SIDE_PER_LOG2: Mm = 10_000;

/// Distinct tint (RGB 0..1, three decimals) per Section_Type.
pub fn tint(t: SectionType) -> [f64; 3] {
    match t {
        SectionType::Code => [0.25, 0.55, 1.0],
        SectionType::Rodata => [1.0, 0.62, 0.2],
        SectionType::Data => [0.3, 0.85, 0.45],
        SectionType::Other => [0.6, 0.35, 0.9],
    }
}

/// `1000 * log2(v)` as an integer, piecewise linear between powers of two (integer-only, so it is
/// bit-identical everywhere). `0` for `v <= 1`.
pub fn log2_milli(v: u64) -> u64 {
    if v <= 1 {
        return 0;
    }
    let k = 63 - v.leading_zeros() as u64;
    let base = 1u128 << k;
    let frac = ((v as u128 - base) * 1000 / base) as u64;
    k * 1000 + frac
}

/// Base side length (mm) for a section of `section_bytes` bytes.
pub fn base_side(section_bytes: u64) -> Mm {
    let side = (BASE_SIDE_PER_LOG2 as i128 * log2_milli(section_bytes) as i128 / 1000) as Mm;
    side.max(MIN_DISTRICT_SIDE)
}

/// Everything needed to place one District.
#[derive(Debug, Clone)]
pub struct Plan {
    pub section_index: usize,
    pub items: Vec<Item>,
    pub grid: GridSpec,
    /// District rectangle; its size is set by [`Plan::new`], its position by [`pack`].
    pub rect: Box2,
    pub special: bool,
}

impl Plan {
    pub fn new(section_index: usize, section_bytes: u64, items: Vec<Item>, special: bool) -> Self {
        let grid = GridSpec::new(&items);
        let base = base_side(section_bytes);
        let w = base.max(grid.content_w() + 2 * DISTRICT_MARGIN);
        let d = base.max(grid.content_d() + 2 * DISTRICT_MARGIN);
        Plan { section_index, items, grid, rect: Box2::new(0, 0, w, d), special }
    }

    /// Top-left corner of the (centered) grid once the District has been positioned.
    pub fn grid_origin(&self) -> (Mm, Mm) {
        (
            self.rect.x0 + (self.rect.width() - self.grid.content_w()) / 2,
            self.rect.z0 + (self.rect.depth() - self.grid.content_d()) / 2,
        )
    }
}

/// One row of districts: plan indices `first..last` (exclusive), spanning `z0 .. z0 + depth`.
#[derive(Debug, Clone, Copy)]
pub struct Row {
    pub z0: Mm,
    pub depth: Mm,
    pub first: usize,
    pub last: usize,
    /// Right edge of the last District in the row.
    pub right: Mm,
}

/// Position the (already ordered) plans. Returns the rows, which also describe the Avenues.
pub fn pack(plans: &mut [Plan]) -> Vec<Row> {
    let mut rows: Vec<Row> = Vec::new();
    if plans.is_empty() {
        return rows;
    }
    let total_area: u128 = plans.iter().map(|p| p.rect.width() as u128 * p.rect.depth() as u128).sum();
    let max_w = plans.iter().map(|p| p.rect.width()).max().unwrap_or(0);
    let side = ceil_sqrt(total_area.min(u64::MAX as u128) as u64) as Mm;
    let limit = max_w.max(side + side / 2);

    let mut cursor_x: Mm = 0;
    let mut row_z: Mm = 0;
    let mut row_depth: Mm = 0;
    let mut first = 0usize;
    for i in 0..plans.len() {
        let (w, d) = (plans[i].rect.width(), plans[i].rect.depth());
        if i > first && cursor_x + w > limit {
            rows.push(Row { z0: row_z, depth: row_depth, first, last: i, right: cursor_x - AVENUE_WIDTH_MM });
            row_z += row_depth + AVENUE_WIDTH_MM;
            cursor_x = 0;
            row_depth = 0;
            first = i;
        }
        plans[i].rect = Box2::new(cursor_x, row_z, w, d);
        cursor_x += w + AVENUE_WIDTH_MM;
        row_depth = row_depth.max(d);
    }
    rows.push(Row { z0: row_z, depth: row_depth, first, last: plans.len(), right: cursor_x - AVENUE_WIDTH_MM });
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log2_milli_examples() {
        assert_eq!(log2_milli(0), 0);
        assert_eq!(log2_milli(1), 0);
        assert_eq!(log2_milli(2), 1000);
        assert_eq!(log2_milli(1024), 10_000);
        assert_eq!(log2_milli(1536), 10_500);
    }

    #[test]
    fn base_side_grows_with_size() {
        assert_eq!(base_side(0), MIN_DISTRICT_SIDE);
        assert!(base_side(1 << 20) > base_side(1 << 12));
    }

    #[test]
    fn tints_are_distinct() {
        let all = [SectionType::Code, SectionType::Rodata, SectionType::Data, SectionType::Other].map(tint);
        for i in 0..4 {
            for j in i + 1..4 {
                assert_ne!(all[i], all[j]);
            }
        }
    }
}
