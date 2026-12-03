//! Deterministic layout engine. Output types are serialized verbatim into City_JSON `layout`.
//! Coordinates: glTF Y-up meters. X/Z is the ground plane. Every number is quantized to 0.001.
//! `Building.pos` / `StackedBuilding.base` are the ground-center of the footprint (y = 0).
//! Footprint width extends along X, depth along Z (before `rot_y`; layout uses rot_y = 0 for buildings).
use crate::manifest::{BuildingManifest, PropsManifest};
use crate::{FunctionRole, SectionType, Tier1Data};
use archetype::Archetype;
use grid::{mm_ceil, to_m, Box2, GridSpec, Item, ItemKind};
use serde::{Deserialize, Serialize};

pub mod archetype;
pub mod district;
pub mod grid;
pub mod lit;
pub mod props;
pub mod stack;

pub const STACK_THRESHOLD: u64 = 262_144;
pub const RUIN_SIZE_THRESHOLD: u64 = 1_024;
pub const HIGH_ENTROPY_THRESHOLD: f64 = 7.0;
/// Fixed Avenue width in meters between neighboring Districts.
pub use district::AVENUE_WIDTH;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Vec3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

/// Ground rectangle: min corner `(x, z)` and size `(width along X, depth along Z)`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub x: f64,
    pub z: f64,
    pub width: f64,
    pub depth: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct District {
    pub section_index: usize,
    pub rect: Rect,
    /// Section name.
    pub label: String,
    pub section_type: SectionType,
    /// RGB 0..1, distinct per section type.
    pub tint: [f64; 3],
    /// Contains an `entry` or `export` building.
    pub special: bool,
}

/// A single-piece building or a `sign`. For signs `func_index` is null and `string_index` is set.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Building {
    pub func_index: Option<usize>,
    pub string_index: Option<usize>,
    /// Building manifest asset id, e.g. "shack", "sign", "ruin_tall".
    pub archetype: String,
    pub pos: Vec3,
    pub rot_y: f64,
    /// Always 1.0 for non-stacked buildings.
    pub y_scale: f64,
    pub lit_fraction: f64,
}

/// tier_base at k=0, `n_mid` x tier_mid at k=1..=n_mid, tier_roof at k=n_mid+1; piece k at y = base.y + k*stackStep.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StackedBuilding {
    pub func_index: usize,
    pub base: Vec3,
    pub n_mid: u32,
    pub lit_fraction: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PropInstance {
    /// Props manifest `name`, e.g. "prop_streetlamp".
    pub name: String,
    pub pos: Vec3,
    pub rot_y: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Layout {
    pub districts: Vec<District>,
    pub buildings: Vec<Building>,
    pub stacks: Vec<StackedBuilding>,
    pub props: Vec<PropInstance>,
}

/// Quantize to 0.001 using integer millimeter arithmetic (platform independent).
pub fn quantize(v: f64) -> f64 {
    (v * 1000.0).round() as i64 as f64 / 1000.0
}

/// Compute the city layout. Pure and deterministic: same input, byte-identical serialized output.
///
/// Pipeline: items (functions then signs, ascending address) per section -> one `district::Plan`
/// per non-empty section -> `district::pack` (ascending vaddr, rows separated by Avenues) ->
/// row-major grid placement -> props. All arithmetic is integer millimeters (see `grid.rs`).
pub fn layout(t1: &Tier1Data, buildings: &BuildingManifest, props: &PropsManifest) -> Layout {
    let specs = props::PropSpecs::from_manifest(props);
    let nsec = t1.sections.len();
    let mut per_section: Vec<Vec<Item>> = vec![Vec::new(); nsec];

    let stack_fp = stack::footprint(buildings).map(|(w, d)| (mm_ceil(w), mm_ceil(d)));

    // Functions in ascending address order (ties by index).
    let mut order: Vec<usize> = (0..t1.functions.len()).collect();
    order.sort_by_key(|&i| (t1.functions[i].addr, i));
    for i in order {
        let f = &t1.functions[i];
        if f.section_index >= nsec {
            continue;
        }
        let chosen: Option<(ItemKind, i64, i64)> = match archetype::archetype_for(f.role, f.size, buildings) {
            Some(Archetype::Id(id)) => archetype::footprint(buildings, &id)
                .map(|(w, d)| (ItemKind::Single(id), mm_ceil(w), mm_ceil(d))),
            Some(Archetype::Stack) => match (stack::n_mid(buildings, f.size), stack_fp) {
                (Some(n_mid), Some((w, d))) => Some((ItemKind::Stack { n_mid }, w, d)),
                // Manifest without tier pieces: fall back to the largest single-piece function archetype.
                _ => archetype::function_bucket(buildings, STACK_THRESHOLD - 1).and_then(|id| {
                    archetype::footprint(buildings, id)
                        .map(|(w, d)| (ItemKind::Single(id.to_string()), mm_ceil(w), mm_ceil(d)))
                }),
            },
            None => None,
        };
        if let Some((kind, fw, fd)) = chosen {
            per_section[f.section_index].push(Item {
                func_index: Some(i),
                string_index: None,
                kind,
                fw,
                fd,
                lit: lit::lit_fraction(f.role, f.entropy),
                role: Some(f.role),
                entropy: if f.entropy.is_finite() { f.entropy } else { 0.0 },
            });
        }
    }

    // Signs, ascending string address.
    if let Some((sw, sd)) = archetype::footprint(buildings, "sign") {
        let (fw, fd) = (mm_ceil(sw), mm_ceil(sd));
        let mut sorder: Vec<usize> = (0..t1.strings.len()).collect();
        sorder.sort_by_key(|&i| (t1.strings[i].addr, i));
        for i in sorder {
            let s = &t1.strings[i];
            if s.section_index >= nsec {
                continue;
            }
            per_section[s.section_index].push(Item {
                func_index: None,
                string_index: Some(i),
                kind: ItemKind::Sign,
                fw,
                fd,
                lit: lit::SIGN_LIT_FRACTION,
                role: None,
                entropy: 0.0,
            });
        }
    }

    // One plan per non-empty section, ordered by ascending virtual address.
    let mut sec_order: Vec<usize> = (0..nsec).collect();
    sec_order.sort_by_key(|&i| (t1.sections[i].vaddr, i));
    let mut plans: Vec<district::Plan> = Vec::new();
    for si in sec_order {
        let items = std::mem::take(&mut per_section[si]);
        if items.is_empty() {
            continue;
        }
        let sec = &t1.sections[si];
        let special = items.iter().any(|it| matches!(it.role, Some(FunctionRole::Entry | FunctionRole::Export)));
        let bytes = if sec.vsize == 0 { sec.file_size } else { sec.vsize };
        plans.push(district::Plan::new(si, bytes, items, special));
    }
    let rows = district::pack(&mut plans);

    let mut out = Layout { districts: Vec::new(), buildings: Vec::new(), stacks: Vec::new(), props: Vec::new() };

    for plan in &plans {
        let sec = &t1.sections[plan.section_index];
        out.districts.push(District {
            section_index: plan.section_index,
            rect: Rect {
                x: to_m(plan.rect.x0),
                z: to_m(plan.rect.z0),
                width: to_m(plan.rect.width()),
                depth: to_m(plan.rect.depth()),
            },
            label: sec.name.clone(),
            section_type: sec.section_type,
            tint: district::tint(sec.section_type),
            special: plan.special,
        });

        let (ox, oz) = plan.grid_origin();
        for (k, item) in plan.items.iter().enumerate() {
            let cell = plan.grid.cell(k, ox, oz);
            let (cx, cz) = GridSpec::center(&cell);
            let pos = Vec3 { x: to_m(cx), y: 0.0, z: to_m(cz) };
            match &item.kind {
                ItemKind::Single(id) => out.buildings.push(Building {
                    func_index: item.func_index,
                    string_index: None,
                    archetype: id.clone(),
                    pos,
                    rot_y: 0.0,
                    y_scale: 1.0,
                    lit_fraction: item.lit,
                }),
                ItemKind::Sign => out.buildings.push(Building {
                    func_index: None,
                    string_index: item.string_index,
                    archetype: "sign".to_string(),
                    pos,
                    rot_y: 0.0,
                    y_scale: 1.0,
                    lit_fraction: item.lit,
                }),
                ItemKind::Stack { n_mid } => {
                    if let Some(fi) = item.func_index {
                        out.stacks.push(StackedBuilding { func_index: fi, base: pos, n_mid: *n_mid, lit_fraction: item.lit });
                    }
                }
            }

            if let (Some(role), Some(fi)) = (item.role, item.func_index) {
                let needs = props::Needs {
                    pumpkins: matches!(role, FunctionRole::Entry | FunctionRole::Export),
                    ruin: role == FunctionRole::Ruin,
                    wisp: item.entropy >= HIGH_ENTROPY_THRESHOLD,
                };
                if needs.pumpkins || needs.ruin || needs.wisp {
                    let bld = Box2::around(cx, cz, item.fw, item.fd);
                    props::place_around(&specs, &cell, &bld, needs, t1.functions[fi].addr, &mut out.props);
                }
            }
        }

        // Unused trailing cells and the District margin get dead trees.
        for k in plan.items.len()..plan.grid.cols * plan.grid.rows {
            let cell = plan.grid.cell(k, ox, oz);
            props::tree_in_cell(&specs, &cell, t1.sections[plan.section_index].vaddr.wrapping_add(k as u64), &mut out.props);
        }
        props::margin_trees(&specs, &plan.rect, sec.vaddr, &mut out.props);
        if plan.special {
            props::fence_ring(&specs, &plan.rect, &mut out.props);
        }
    }

    // Streetlamps along every Avenue: between neighbors in a row, and between consecutive rows.
    for (r, row) in rows.iter().enumerate() {
        for p in row.first..row.last.saturating_sub(1) {
            let x0 = plans[p].rect.x1;
            let strip = Box2 { x0, z0: row.z0, x1: x0 + district::AVENUE_WIDTH_MM, z1: row.z0 + row.depth };
            props::avenue_lamps(&specs, &strip, true, &mut out.props);
        }
        if let Some(next) = rows.get(r + 1) {
            let z0 = row.z0 + row.depth;
            let strip = Box2 {
                x0: 0,
                z0,
                x1: row.right.max(next.right),
                z1: z0 + district::AVENUE_WIDTH_MM,
            };
            props::avenue_lamps(&specs, &strip, false, &mut out.props);
        }
    }

    out
}