//! Road lattice: every road is a set of 6 m x 6 m tiles on a global grid (`ROAD_TILE`).
//!
//! Corridors between districts and the streets inside districts are added as lattice-aligned
//! rectangles, each tagged with the axis it runs along. A tile belonging to roads of both axes is
//! an intersection (`cross`); any other tile is a `straight` running along X (rotation 0) or along
//! Z (rotation pi/2). A 12 m arterial is two adjacent straight tiles. Output order is ascending
//! `(z, x)`, so it is deterministic.
use super::grid::{Box2, Mm, ROAD_TILE};
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Straight,
    /// Straight tile running along Z (rotated a quarter turn).
    StraightZ,
    Cross,
}

/// One classified tile at lattice coordinates `(ix, iz)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tile {
    pub ix: i64,
    pub iz: i64,
    pub kind: Kind,
}

impl Tile {
    /// Tile center in millimeters.
    pub fn center(&self) -> (Mm, Mm) {
        (self.ix * ROAD_TILE + ROAD_TILE / 2, self.iz * ROAD_TILE + ROAD_TILE / 2)
    }
}

/// Direction a road runs in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    X,
    Z,
}

#[derive(Debug, Clone, Default)]
pub struct RoadMap {
    along_x: HashSet<(i64, i64)>,
    along_z: HashSet<(i64, i64)>,
}

impl RoadMap {
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of distinct road tiles.
    pub fn len(&self) -> usize {
        self.along_x.union(&self.along_z).count()
    }

    pub fn is_empty(&self) -> bool {
        self.along_x.is_empty() && self.along_z.is_empty()
    }

    /// True when `(ix, iz)` is a road tile of either axis.
    pub fn contains(&self, ix: i64, iz: i64) -> bool {
        self.along_x.contains(&(ix, iz)) || self.along_z.contains(&(ix, iz))
    }

    /// Adds every tile covered by the lattice-aligned rectangle `[x0, x1) x [z0, z1)` as a road
    /// running along `axis`.
    pub fn add_rect(&mut self, axis: Axis, x0: Mm, z0: Mm, x1: Mm, z1: Mm) {
        debug_assert!(x0 % ROAD_TILE == 0 && z0 % ROAD_TILE == 0 && x1 % ROAD_TILE == 0 && z1 % ROAD_TILE == 0);
        let set = match axis {
            Axis::X => &mut self.along_x,
            Axis::Z => &mut self.along_z,
        };
        for iz in z0.div_euclid(ROAD_TILE)..z1.div_euclid(ROAD_TILE) {
            for ix in x0.div_euclid(ROAD_TILE)..x1.div_euclid(ROAD_TILE) {
                set.insert((ix, iz));
            }
        }
    }

    /// True when `b` overlaps any road tile (positive area).
    pub fn hits(&self, b: &Box2) -> bool {
        if self.is_empty() || b.x1 <= b.x0 || b.z1 <= b.z0 {
            return false;
        }
        for iz in b.z0.div_euclid(ROAD_TILE)..=(b.z1 - 1).div_euclid(ROAD_TILE) {
            for ix in b.x0.div_euclid(ROAD_TILE)..=(b.x1 - 1).div_euclid(ROAD_TILE) {
                if self.contains(ix, iz) {
                    return true;
                }
            }
        }
        false
    }

    /// Classified tiles in ascending `(iz, ix)` order.
    pub fn tiles(&self) -> Vec<Tile> {
        let mut cells: Vec<(i64, i64)> = self.along_x.union(&self.along_z).copied().collect();
        cells.sort_unstable_by_key(|&(ix, iz)| (iz, ix));
        cells
            .into_iter()
            .map(|(ix, iz)| {
                let kind = match (self.along_x.contains(&(ix, iz)), self.along_z.contains(&(ix, iz))) {
                    (true, true) => Kind::Cross,
                    (false, true) => Kind::StraightZ,
                    _ => Kind::Straight,
                };
                Tile { ix, iz, kind }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plus_shape_has_one_cross() {
        let t = ROAD_TILE;
        let mut m = RoadMap::new();
        m.add_rect(Axis::X, 0, t, 3 * t, 2 * t); // horizontal bar through (0..3, 1)
        m.add_rect(Axis::Z, t, 0, 2 * t, 3 * t); // vertical bar through (1, 0..3)
        assert_eq!(m.len(), 5);
        let tiles = m.tiles();
        let kind = |ix, iz| tiles.iter().find(|t| t.ix == ix && t.iz == iz).unwrap().kind;
        assert_eq!(kind(1, 1), Kind::Cross);
        assert_eq!(kind(0, 1), Kind::Straight);
        assert_eq!(kind(2, 1), Kind::Straight);
        assert_eq!(kind(1, 0), Kind::StraightZ);
        assert_eq!(kind(1, 2), Kind::StraightZ);
        assert_eq!(tiles[0].center(), (t + t / 2, t / 2));
    }

    #[test]
    fn a_wide_arterial_is_two_straight_tiles_not_intersections() {
        let t = ROAD_TILE;
        let mut m = RoadMap::new();
        m.add_rect(Axis::X, 0, 0, 4 * t, 2 * t);
        assert!(m.tiles().iter().all(|t| t.kind == Kind::Straight));
        assert_eq!(m.len(), 8);
    }

    #[test]
    fn hits_uses_positive_area() {
        let t = ROAD_TILE;
        let mut m = RoadMap::new();
        m.add_rect(Axis::X, t, t, 2 * t, 2 * t);
        assert!(m.hits(&Box2 { x0: t + 10, z0: t + 10, x1: t + 20, z1: t + 20 }));
        assert!(!m.hits(&Box2 { x0: 0, z0: 0, x1: t, z1: t }));
        assert!(m.hits(&Box2 { x0: 0, z0: 0, x1: t + 1, z1: t + 1 }));
        assert!(!m.hits(&Box2 { x0: 2 * t, z0: t, x1: 3 * t, z1: 2 * t }));
    }
}