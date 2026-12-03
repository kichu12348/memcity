//! Shared helpers for the layout tests (not a test crate by itself).
#![allow(dead_code)]
use memcity_core::layout::Layout;
use memcity_core::manifest::{BuildingManifest, PropsManifest};
use memcity_core::{
    DiscoverySource, FunctionRecord, FunctionRole, Section, SectionFlags, SectionType, StringRecord, Tier1Data,
};
use proptest::prelude::*;
use std::path::PathBuf;

pub fn manifests() -> (BuildingManifest, PropsManifest) {
    let b = BuildingManifest::from_json(include_str!("../../../../assets/buildings/manifest.json")).unwrap();
    let p = PropsManifest::from_json(include_str!("../../../../assets/props/manifest.json")).unwrap();
    (b, p)
}

pub fn fixture(name: &str) -> Vec<u8> {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures").join(name);
    std::fs::read(&p).unwrap_or_else(|e| panic!("read {}: {e}", p.display()))
}

pub fn layout_bytes(t1: &Tier1Data) -> Vec<u8> {
    let (b, p) = manifests();
    serde_json::to_vec(&memcity_core::layout::layout(t1, &b, &p)).unwrap()
}

/// Roles after the city-wide limits (what the layout actually draws).
pub fn effective(t1: &Tier1Data) -> Vec<FunctionRole> {
    memcity_core::roles::effective_roles(&t1.functions, t1.entry_addr)
}

pub fn run_layout(t1: &Tier1Data) -> Layout {
    let (b, p) = manifests();
    memcity_core::layout::layout(t1, &b, &p)
}

// ---------------------------------------------------------------------------------------------
// Geometry (f64 meters)

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect2 {
    pub x0: f64,
    pub z0: f64,
    pub x1: f64,
    pub z1: f64,
}

impl Rect2 {
    pub fn centered(x: f64, z: f64, w: f64, d: f64) -> Self {
        Rect2 { x0: x - w / 2.0, z0: z - d / 2.0, x1: x + w / 2.0, z1: z + d / 2.0 }
    }

    pub fn overlaps(&self, o: &Rect2) -> bool {
        const EPS: f64 = 1e-9;
        self.x0 < o.x1 - EPS && o.x0 < self.x1 - EPS && self.z0 < o.z1 - EPS && o.z0 < self.z1 - EPS
    }

    /// Shrunk by `by` on every side (absorbs the 0.001 rad quantization of 90-degree rotations).
    pub fn shrunk(&self, by: f64) -> Rect2 {
        Rect2 { x0: self.x0 + by, z0: self.z0 + by, x1: self.x1 - by, z1: self.z1 - by }
    }

    pub fn contains(&self, o: &Rect2) -> bool {
        const EPS: f64 = 1e-9;
        o.x0 >= self.x0 - EPS && o.x1 <= self.x1 + EPS && o.z0 >= self.z0 - EPS && o.z1 <= self.z1 + EPS
    }
}

/// Footprint boxes of every building, sign and stack in the layout (index = order in the layout:
/// buildings first, then stacks).
pub fn building_boxes(l: &Layout, bm: &BuildingManifest) -> Vec<Rect2> {
    let mut v = Vec::new();
    for b in &l.buildings {
        let a = bm.asset(&b.archetype).unwrap_or_else(|| panic!("unknown archetype {}", b.archetype));
        v.push(Rect2::centered(b.pos.x, b.pos.z, a.bbox.width, a.bbox.depth));
    }
    for s in &l.stacks {
        let (mut w, mut d) = (0.0f64, 0.0f64);
        for id in ["tier_base", "tier_mid", "tier_roof"] {
            let a = bm.asset(id).unwrap();
            w = w.max(a.bbox.width);
            d = d.max(a.bbox.depth);
        }
        v.push(Rect2::centered(s.base.x, s.base.z, w, d));
    }
    v
}

/// Axis-aligned bounding box of a prop footprint rotated by `rot_y` (conservative for the real footprint).
pub fn prop_boxes(l: &Layout, pm: &PropsManifest) -> Vec<Rect2> {
    l.props
        .iter()
        .map(|p| {
            let e = pm.prop(&p.name).unwrap_or_else(|| panic!("unknown prop {}", p.name));
            let (c, s) = (p.rot_y.cos().abs(), p.rot_y.sin().abs());
            let (fw, fd) = (e.footprint[0], e.footprint[1]);
            Rect2::centered(p.pos.x, p.pos.z, fw * c + fd * s, fw * s + fd * c)
        })
        .collect()
}

/// First overlapping pair within `boxes` (sweep over x, O(n log n + active)).
pub fn find_overlap(boxes: &[Rect2]) -> Option<(usize, usize)> {
    let mut idx: Vec<usize> = (0..boxes.len()).collect();
    idx.sort_by(|&a, &b| boxes[a].x0.partial_cmp(&boxes[b].x0).unwrap().then(a.cmp(&b)));
    let mut active: Vec<usize> = Vec::new();
    for &i in &idx {
        let cur = boxes[i];
        active.retain(|&j| boxes[j].x1 > cur.x0 + 1e-9);
        for &j in &active {
            if boxes[j].overlaps(&cur) {
                return Some((j, i));
            }
        }
        active.push(i);
    }
    None
}

/// First `(a_index, b_index)` where a box of `a` overlaps a box of `b`.
pub fn find_overlap_between(a: &[Rect2], b: &[Rect2]) -> Option<(usize, usize)> {
    let mut all: Vec<(Rect2, bool, usize)> = Vec::with_capacity(a.len() + b.len());
    all.extend(a.iter().enumerate().map(|(i, r)| (*r, false, i)));
    all.extend(b.iter().enumerate().map(|(i, r)| (*r, true, i)));
    all.sort_by(|x, y| x.0.x0.partial_cmp(&y.0.x0).unwrap());
    let mut active: Vec<(Rect2, bool, usize)> = Vec::new();
    for cur in &all {
        active.retain(|o| o.0.x1 > cur.0.x0 + 1e-9);
        for o in &active {
            if o.1 != cur.1 && o.0.overlaps(&cur.0) {
                return Some(if o.1 { (cur.2, o.2) } else { (o.2, cur.2) });
            }
        }
        active.push(*cur);
    }
    None
}

// ---------------------------------------------------------------------------------------------
// Synthetic Tier1Data

pub fn section(name: &str, vaddr: u64, vsize: u64, ty: SectionType) -> Section {
    Section {
        name: name.to_string(),
        vaddr,
        vsize,
        file_offset: 0,
        file_size: vsize,
        section_type: ty,
        flags: SectionFlags { r: true, w: ty == SectionType::Data, x: ty == SectionType::Code },
    }
}

pub fn func(addr: u64, size: u64, role: FunctionRole, entropy: f64, section_index: usize) -> FunctionRecord {
    FunctionRecord {
        addr,
        size,
        raw_name: format!("sub_{addr:x}"),
        demangled_name: format!("sub_{addr:x}"),
        section_index,
        role,
        entropy,
        source: DiscoverySource::Symbol,
    }
}

pub fn string(addr: u64, section_index: usize, text: &str) -> StringRecord {
    StringRecord { addr, section_index, text: text.to_string(), truncated: false }
}

pub fn tier1(sections: Vec<Section>, mut functions: Vec<FunctionRecord>, mut strings: Vec<StringRecord>) -> Tier1Data {
    functions.sort_by_key(|f| f.addr);
    strings.sort_by_key(|s| s.addr);
    let entry_addr = functions.iter().find(|f| f.role == FunctionRole::Entry).map(|f| f.addr);
    let strings_total = strings.len();
    let functions_total = functions.len();
    Tier1Data { sections, functions, functions_total, strings, strings_total, warnings: 0, entry_addr }
}

/// Deterministic xorshift for non-proptest synthetic data.
pub struct Rng(pub u64);

impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

/// `n` functions with a mix of sizes (incl. ruins, high entropy, stacked) in one big code section
/// plus a rodata section with `n_strings` strings, a data section and one entry and one export.
pub fn synthetic(n: usize, n_strings: usize, seed: u64) -> Tier1Data {
    let mut rng = Rng(seed | 1);
    let secs = vec![
        section(".text", 0x40_1000, 0x1000_0000, SectionType::Code),
        section(".rdata", 0x4000_0000, 0x10_0000, SectionType::Rodata),
        section(".data", 0x5000_0000, 0x1000, SectionType::Data),
        section(".plt", 0x6000_0000, 0x1000, SectionType::Code),
    ];
    let mut fs = Vec::with_capacity(n);
    for i in 0..n {
        let r = rng.next();
        let size = match r % 16 {
            0 => 1 + (r >> 8) % 63,
            1..=6 => 1 + (r >> 8) % 300,
            7..=10 => 1 + (r >> 8) % 5000,
            11..=13 => 1 + (r >> 8) % 70_000,
            14 => 65_536 + (r >> 8) % 200_000,
            _ => {
                if i % 400 == 15 {
                    262_144 + (r >> 8) % 4_000_000
                } else {
                    1 + (r >> 8) % 2000
                }
            }
        };
        let role = match (r >> 40) % 12 {
            0 => FunctionRole::Ruin,
            1 if i > 0 => FunctionRole::Export,
            _ => FunctionRole::Function,
        };
        let entropy = ((r >> 48) % 8001) as f64 / 1000.0;
        let sec = if i % 97 == 0 { 3 } else { 0 };
        let addr = if sec == 3 { 0x6000_0000 + i as u64 * 4 } else { 0x40_1000 + i as u64 * 0x100 };
        fs.push(func(addr, size, role, entropy, sec));
    }
    if n > 0 {
        fs[0].role = FunctionRole::Entry;
    }
    let ss: Vec<StringRecord> = (0..n_strings)
        .map(|i| string(0x4000_0000 + i as u64 * 16, 1, &format!("string number {i}")))
        .collect();
    tier1(secs, fs, ss)
}

// ---------------------------------------------------------------------------------------------
// proptest strategies

const INTERESTING_SIZES: [u64; 24] = [
    0, 1, 63, 64, 255, 256, 1023, 1024, 4095, 4096, 16383, 16384, 65535, 65536, 262_143, 262_144, 262_145, 524_287,
    524_288, 1_048_576, 2_097_152, 33_554_432, 1 << 40, u64::MAX / 4,
];

pub fn arb_size() -> impl Strategy<Value = u64> {
    prop_oneof![
        3 => proptest::sample::select(INTERESTING_SIZES.to_vec()),
        3 => 0u64..70_000,
        1 => 0u64..(1 << 26),
    ]
}

pub fn arb_role() -> impl Strategy<Value = FunctionRole> {
    prop_oneof![
        1 => Just(FunctionRole::Entry),
        1 => Just(FunctionRole::Export),
        1 => Just(FunctionRole::Ruin),
        3 => Just(FunctionRole::Function),
    ]
}

fn arb_section_type() -> impl Strategy<Value = SectionType> {
    prop_oneof![
        Just(SectionType::Code),
        Just(SectionType::Rodata),
        Just(SectionType::Data),
        Just(SectionType::Other),
    ]
}

/// Random but structurally valid Tier1Data (1..5 sections; functions and strings anywhere).
pub fn arb_tier1() -> impl Strategy<Value = Tier1Data> {
    (
        proptest::collection::vec((arb_section_type(), 0u64..0x400_0000, 0u64..0x20_0000), 1..6),
        proptest::collection::vec((any::<u8>(), arb_size(), arb_role(), 0u32..=8000, 0u64..0x10_0000), 0..70),
        proptest::collection::vec((any::<u8>(), 0u64..0x10_0000), 0..25),
    )
        .prop_map(|(secs, funcs, strs)| {
            let sections: Vec<Section> = secs
                .iter()
                .enumerate()
                .map(|(i, (ty, base, size))| section(&format!(".s{i}"), (i as u64 + 1) * 0x1000_0000 + base, *size, *ty))
                .collect();
            let n = sections.len();
            let functions: Vec<FunctionRecord> = funcs
                .iter()
                .enumerate()
                .map(|(i, (s, size, role, e, off))| {
                    let si = *s as usize % n;
                    func(sections[si].vaddr + off * 16 + i as u64, *size, *role, f64::from(*e) / 1000.0, si)
                })
                .collect();
            let strings: Vec<StringRecord> = strs
                .iter()
                .enumerate()
                .map(|(i, (s, off))| {
                    let si = *s as usize % n;
                    string(sections[si].vaddr + off * 8 + i as u64, si, &format!("str{i}"))
                })
                .collect();
            tier1(sections, functions, strings)
        })
}
