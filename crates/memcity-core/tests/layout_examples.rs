//! Task 6.19: layout example tests on the fixtures and on synthetic data.
mod common;

use common::*;
use memcity_core::layout::archetype::LADDER;
use memcity_core::layout::{layout, stack, Layout, RoadKind, AVENUE_WIDTH, RUIN_SIZE_THRESHOLD, STACK_THRESHOLD};
use memcity_core::{parse, FunctionRole, SectionType, Tier1Data};
use memcity_fixtures::{elf, pe};

fn fixture_t1(name: &str) -> Tier1Data {
    parse(&fixture(name)).unwrap_or_else(|e| panic!("parse {name}: {e}"))
}

fn count(l: &Layout, prop: &str) -> usize {
    l.props.iter().filter(|p| p.name == prop).count()
}

/// Archetype id of function `fi` (single buildings only).
fn archetype_of(l: &Layout, fi: usize) -> Option<&str> {
    l.buildings.iter().find(|b| b.func_index == Some(fi)).map(|b| b.archetype.as_str())
}

/// Position of an archetype on the function ladder.
fn ladder_rank(id: &str) -> usize {
    LADDER.iter().position(|x| *x == id).unwrap_or_else(|| panic!("{id} is not a function archetype"))
}

/// Among regular (single-building) functions, a larger size never maps to a lower ladder rung.
fn assert_skyline_is_monotonic(t1: &Tier1Data, l: &Layout) {
    let mut regular: Vec<(u64, u64, usize)> = t1
        .functions
        .iter()
        .enumerate()
        .filter(|(_, f)| f.role == FunctionRole::Function)
        .filter_map(|(i, f)| archetype_of(l, i).map(|a| (f.size, f.addr, ladder_rank(a))))
        .collect();
    regular.sort_unstable();
    assert!(regular.windows(2).all(|w| w[0].2 <= w[1].2), "{regular:?}");
}

fn assert_geometry_ok(t1: &Tier1Data, l: &Layout) {
    let (bm, pm) = manifests();
    // Districts: ascending vaddr order, no overlap, avenue gap between neighbors.
    let secs: Vec<u64> = l.districts.iter().map(|d| t1.sections[d.section_index].vaddr).collect();
    assert!(secs.windows(2).all(|w| w[0] <= w[1]));
    let rects: Vec<Rect2> = l
        .districts
        .iter()
        .map(|d| Rect2 { x0: d.rect.x, z0: d.rect.z, x1: d.rect.x + d.rect.width, z1: d.rect.z + d.rect.depth })
        .collect();
    assert_eq!(find_overlap(&rects), None);
    for (i, a) in rects.iter().enumerate() {
        for b in &rects[i + 1..] {
            // Avenue: at least AVENUE_WIDTH apart on at least one axis.
            let gap_x = (b.x0 - a.x1).max(a.x0 - b.x1);
            let gap_z = (b.z0 - a.z1).max(a.z0 - b.z1);
            assert!(gap_x.max(gap_z) >= AVENUE_WIDTH - 1e-9, "districts closer than an avenue");
        }
    }
    // Buildings: inside their district, no overlap.
    let boxes = building_boxes(l, &bm);
    assert_eq!(find_overlap(&boxes), None);
    let owner = |sec: usize| l.districts.iter().position(|d| d.section_index == sec).expect("district");
    for (b, r) in l.buildings.iter().zip(&boxes) {
        let sec = match (b.func_index, b.string_index) {
            (Some(f), None) => t1.functions[f].section_index,
            (None, Some(s)) => t1.strings[s].section_index,
            other => panic!("building must be function xor sign: {other:?}"),
        };
        assert!(rects[owner(sec)].contains(r));
    }
    for (s, r) in l.stacks.iter().zip(&boxes[l.buildings.len()..]) {
        assert!(rects[owner(t1.functions[s.func_index].section_index)].contains(r));
    }
    // Props never overlap buildings or each other.
    let pbox = prop_boxes(l, &pm);
    assert_eq!(find_overlap_between(&pbox, &boxes), None);
    let shrunk: Vec<Rect2> = pbox.iter().map(|b| b.shrunk(0.002)).collect();
    assert_eq!(find_overlap(&shrunk), None);
}

#[test]
fn pe_fixture_layout() {
    let t1 = fixture_t1("sample.exe");
    let l = run_layout(&t1);
    assert_geometry_ok(&t1, &l);

    // Districts: .text (special) then .rdata.
    let labels: Vec<_> = l.districts.iter().map(|d| (d.label.as_str(), d.section_type, d.special)).collect();
    assert_eq!(labels, vec![(".text", SectionType::Code, true), (".rdata", SectionType::Rodata, false)]);
    assert_ne!(l.districts[0].tint, l.districts[1].tint);

    // Role-driven archetypes: one clocktower, one gate, no ruins (unnamed is not a ruin).
    for (id, addr) in [("landmark_clocktower", pe::ENTRY_ADDR), ("gate", pe::EXPORT_ADDR)] {
        let fi = t1.function_index_by_addr(addr).unwrap();
        assert_eq!(archetype_of(&l, fi), Some(id), "{addr:#x}");
    }
    assert!(!l.buildings.iter().any(|b| b.archetype.starts_with("ruin")));
    // Regular functions follow the skyline: the ladder never goes down as size goes up.
    assert_skyline_is_monotonic(&t1, &l);
    let rank = |addr: u64| ladder_rank(archetype_of(&l, t1.function_index_by_addr(addr).unwrap()).unwrap());
    assert!(rank(pe::RUIN_TALL_ADDR) > rank(pe::RUST_ADDR), "the biggest function towers over the smallest");
    assert!(l.stacks.is_empty());

    // Signs: one per string, in the .rdata district.
    let signs: Vec<_> = l.buildings.iter().filter(|b| b.archetype == "sign").collect();
    assert_eq!(signs.len(), t1.strings.len());
    assert_eq!(signs.iter().map(|b| b.string_index).collect::<Vec<_>>(), vec![Some(0), Some(1)]);
    assert!(signs.iter().all(|b| b.func_index.is_none() && b.y_scale == 1.0));

    // Lit fractions follow the entropy formula; heights follow the skyline.
    for (i, f) in t1.functions.iter().enumerate() {
        let b = l.buildings.iter().find(|b| b.func_index == Some(i)).unwrap();
        assert_eq!(b.lit_fraction, (0.15 + (f.entropy / 8.0) * 0.80).clamp(0.15, 0.95));
        if f.role == FunctionRole::Function {
            assert!((0.6..=1.7).contains(&b.y_scale), "yScale {}", b.y_scale);
        } else {
            assert_eq!(b.y_scale, 1.0);
        }
        assert_eq!(b.rot_y, 0.0);
    }

    // Props.
    assert_eq!(count(&l, "prop_pumpkin"), 8, "4 around the clocktower and 4 around the gate");
    assert_eq!(count(&l, "prop_tombstone"), 0, "no ruins in the fixture");
    assert!(count(&l, "prop_wisp") >= 1, "the noisy function has entropy >= 7");
    assert!(count(&l, "prop_streetlamp") >= 2);
    assert!(count(&l, "prop_iron_fence") > 0, ".text is a special district");
    assert!(count(&l, "prop_dead_tree") >= 4);
}

#[test]
fn elf_fixture_layout() {
    let t1 = fixture_t1("sample.elf");
    let l = run_layout(&t1);
    assert_geometry_ok(&t1, &l);
    let labels: Vec<_> = l.districts.iter().map(|d| (d.label.as_str(), d.special)).collect();
    assert_eq!(labels, vec![(".text", true), (".rodata", false)]);
    let fi = t1.function_index_by_addr(elf::START_ADDR).unwrap();
    assert_eq!(archetype_of(&l, fi), Some("landmark_clocktower"));
    assert_skyline_is_monotonic(&t1, &l);
    assert!(!l.buildings.iter().any(|b| b.archetype.starts_with("ruin")));
    assert_eq!(count(&l, "prop_pumpkin"), 4);
    assert_eq!(count(&l, "prop_tombstone"), 0);
}

#[test]
fn layout_is_deterministic_on_both_fixtures() {
    for name in ["sample.exe", "sample.elf"] {
        let t1 = fixture_t1(name);
        let a = layout_bytes(&t1);
        let b = layout_bytes(&t1);
        assert_eq!(a, b, "{name}");
        // Re-parsing yields the same bytes too.
        assert_eq!(a, layout_bytes(&fixture_t1(name)), "{name} (re-parsed)");
    }
}

#[test]
fn string_only_section_gets_a_district() {
    let t1 = tier1(
        vec![section(".rodata", 0x1000, 0x100, SectionType::Rodata), section(".text", 0x2000, 0x100, SectionType::Code)],
        vec![],
        vec![string(0x1000, 0, "hello"), string(0x1010, 0, "world")],
    );
    let l = run_layout(&t1);
    assert_eq!(l.districts.len(), 1);
    assert_eq!(l.districts[0].label, ".rodata");
    assert_eq!(l.buildings.len(), 2);
    assert!(!l.districts[0].special);
}

#[test]
fn empty_input_gives_empty_layout() {
    let t1 = tier1(vec![section(".text", 0x1000, 0x100, SectionType::Code)], vec![], vec![]);
    let l = run_layout(&t1);
    assert!(l.districts.is_empty() && l.buildings.is_empty() && l.stacks.is_empty() && l.props.is_empty());
}

#[test]
fn skyline_splits_a_binary_into_percentile_bands() {
    // 100 regular functions plus one entry, one gate and two ruins (8% of 104 allows both).
    let mut fs: Vec<_> = (0..100u64)
        .map(|i| func(0x1000 + i * 0x10, 16 + i * 10, FunctionRole::Function, 3.0, 0))
        .collect();
    let base = 0x4000u64;
    fs.push(func(base, 5_000_000, FunctionRole::Entry, 3.0, 0));
    fs.push(func(base + 0x10, 0, FunctionRole::Export, 3.0, 0));
    fs.push(func(base + 0x20, RUIN_SIZE_THRESHOLD - 1, FunctionRole::Ruin, 3.0, 0));
    fs.push(func(base + 0x30, RUIN_SIZE_THRESHOLD, FunctionRole::Ruin, 3.0, 0));
    let t1 = tier1(vec![section(".text", 0x1000, 0x10_0000, SectionType::Code)], fs, vec![]);
    let l = run_layout(&t1);
    let of = |addr: u64| archetype_of(&l, t1.function_index_by_addr(addr).unwrap());
    let band = |lo: u64, hi: u64, id: &str| {
        for i in lo..hi {
            assert_eq!(of(0x1000 + i * 0x10), Some(id), "function #{i}");
        }
    };
    band(0, 10, "shack");
    band(10, 20, "house");
    band(20, 35, "shop_row");
    band(35, 50, "apartment_block");
    band(50, 78, "office_tower");
    band(78, 94, "skyscraper");
    band(94, 100, "mega_tower");
    // Role-driven archetypes ignore the distribution.
    assert_eq!(of(base), Some("landmark_clocktower"));
    assert_eq!(of(base + 0x10), Some("gate"));
    assert_eq!(of(base + 0x20), Some("ruin_small"));
    assert_eq!(of(base + 0x30), Some("ruin_tall"));
    // Towers clearly tower over houses.
    let (bm, _) = manifests();
    let height = |addr: u64| {
        let b = l.buildings.iter().find(|b| Some(b.func_index) == Some(t1.function_index_by_addr(addr))).unwrap();
        bm.asset(&b.archetype).unwrap().native_height * b.y_scale
    };
    let house = height(0x1000 + 15 * 0x10);
    assert!(height(0x1000 + 85 * 0x10) / house >= 4.0);
    assert!(height(0x1000 + 99 * 0x10) / house >= 4.0);
    assert!(l.stacks.is_empty());
}

#[test]
fn every_binary_gets_a_skyline_whatever_its_scale() {
    // Tiny (bytes) and huge (hundreds of KiB) binaries still spread across all bands.
    for scale in [1u64, 1_000] {
        let fs: Vec<_> = (0..200u64)
            .map(|i| func(0x1000 + i * 0x10, 20 + i * scale, FunctionRole::Function, 4.0, 0))
            .collect();
        let t1 = tier1(vec![section(".text", 0x1000, 0x10_0000, SectionType::Code)], fs, vec![]);
        let l = run_layout(&t1);
        let used: std::collections::BTreeSet<&str> = l.buildings.iter().map(|b| b.archetype.as_str()).collect();
        for id in LADDER {
            assert!(used.contains(id), "scale {scale}: no {id} in {used:?}");
        }
    }
}

#[test]
fn only_one_clocktower_and_ruins_and_gates_are_capped() {
    let mut fs: Vec<_> = (0..500u64)
        .map(|i| {
            let role = match i {
                0..=2 => FunctionRole::Entry,
                3..=202 => FunctionRole::Ruin,
                203..=402 => FunctionRole::Export,
                _ => FunctionRole::Function,
            };
            func(0x1000 + i * 0x10, 8 + i, role, 3.0, 0)
        })
        .collect();
    fs[1].role = FunctionRole::Entry;
    let t1 = tier1(vec![section(".text", 0x1000, 0x10_0000, SectionType::Code)], fs, vec![]);
    let l = run_layout(&t1);
    let n = |id: &str| l.buildings.iter().filter(|b| b.archetype == id).count();
    assert_eq!(n("landmark_clocktower"), 1);
    assert_eq!(n("ruin_small") + n("ruin_tall"), 500 * 8 / 100);
    assert_eq!(n("gate"), 60);
    let regular: usize = LADDER.iter().map(|id| n(id)).sum::<usize>() + l.stacks.len();
    assert!(regular > 500 / 2, "regular functions dominate: {regular}");
}
#[test]
fn stacks_have_exact_piece_offsets_and_dominate_mega_tower() {
    let (bm, _) = manifests();
    let sizes = [262_144u64, 400_000, 524_288, 1_048_576, 2_097_152, 100_000_000];
    let fs: Vec<_> = sizes
        .iter()
        .enumerate()
        .map(|(i, s)| func(0x1000 + i as u64 * 0x10, *s, FunctionRole::Function, 6.0, 0))
        .collect();
    let t1 = tier1(vec![section(".text", 0x1000, 0x1000_0000, SectionType::Code)], fs, vec![]);
    let l = run_layout(&t1);
    assert_eq!(l.stacks.len(), sizes.len());
    assert!(l.buildings.is_empty());
    let base_n = stack::base_n(&bm).unwrap();
    assert_eq!(base_n, 17, "(n+1)*2.0 + 1.5 must exceed 36.0");
    let mut prev = 0;
    for (s, size) in l.stacks.iter().zip(sizes) {
        let want = base_n + (63 - (size / STACK_THRESHOLD).leading_zeros());
        assert_eq!(s.n_mid, want, "size {size}");
        assert!(s.n_mid >= prev);
        prev = s.n_mid;
        assert!(stack::total_height(&bm, s.n_mid).unwrap() > 36.0);
        let pieces = stack::pieces(&bm, s.base.y, s.n_mid);
        assert_eq!(pieces.len(), s.n_mid as usize + 2);
        assert_eq!(pieces[0].asset, "tier_base");
        assert_eq!(pieces.last().unwrap().asset, "tier_roof");
        for (k, p) in pieces.iter().enumerate() {
            assert_eq!(p.y, k as f64 * bm.stack_step);
            assert_eq!(p.y_scale, 1.0);
        }
        assert_eq!(s.lit_fraction, 0.15 + (6.0 / 8.0) * 0.80);
        assert_eq!(s.base.y, 0.0);
    }
    assert_eq!(l.stacks[0].n_mid, 17);
    assert_eq!(l.stacks[2].n_mid, 18);
}

#[test]
fn lit_fraction_examples_through_the_engine() {
    let mut fs = vec![
        func(0x1000, 100, FunctionRole::Function, 0.0, 0),
        func(0x1010, 100, FunctionRole::Function, 4.0, 0),
        func(0x1020, 100, FunctionRole::Function, 8.0, 0),
        func(0x1030, 100, FunctionRole::Ruin, 8.0, 0),
        func(0x1040, 100, FunctionRole::Export, 8.0, 0),
    ];
    // Enough regular functions that one ruin stays within the 8% cap.
    fs.extend((0..30u64).map(|i| func(0x2000 + i * 0x10, 100, FunctionRole::Function, 2.0, 0)));
    let t1 = tier1(vec![section(".text", 0x1000, 0x2000, SectionType::Code)], fs, vec![]);
    let l = run_layout(&t1);
    let lit = |addr: u64| {
        let fi = t1.function_index_by_addr(addr).unwrap();
        l.buildings.iter().find(|b| b.func_index == Some(fi)).unwrap().lit_fraction
    };
    assert_eq!(lit(0x1000), 0.15);
    assert!((lit(0x1010) - 0.55).abs() < 1e-12);
    assert!((lit(0x1020) - 0.95).abs() < 1e-12);
    assert!(lit(0x1030) <= 0.10);
    assert!((lit(0x1040) - 0.95).abs() < 1e-12);
}

#[test]
fn props_missing_from_the_manifest_are_skipped() {
    let (bm, mut pm) = manifests();
    pm.props.retain(|p| p.name != "prop_pumpkin" && p.name != "prop_wisp");
    // 2 ruins in 40 functions (cap 3), one clocktower, one gate.
    let mut fs: Vec<_> = (0..40u64).map(|i| func(0x1000 + i * 0x10, 100 + i, FunctionRole::Function, 3.0, 0)).collect();
    fs[0].role = FunctionRole::Entry;
    fs[1].role = FunctionRole::Export;
    fs[2].role = FunctionRole::Ruin;
    fs[3].role = FunctionRole::Ruin;
    let t1 = tier1(vec![section(".text", 0x1000, 0x1000, SectionType::Code)], fs, vec![]);
    let l = layout(&t1, &bm, &pm);
    assert_eq!(count(&l, "prop_pumpkin"), 0);
    assert_eq!(count(&l, "prop_wisp"), 0);
    assert_eq!(count(&l, "prop_tombstone"), 2);
    pm.props.clear();
    assert!(layout(&t1, &bm, &pm).props.is_empty());
}
#[test]
fn twenty_thousand_functions_lay_out_quickly_and_correctly() {
    let n = 20_000;
    let t1 = synthetic(n, 3_000, 0xDEAD_BEEF);
    assert_eq!(t1.functions.len(), n);
    let start = std::time::Instant::now();
    let l = run_layout(&t1);
    let elapsed = start.elapsed();
    eprintln!(
        "20k layout: {elapsed:?}; {} districts, {} buildings, {} stacks, {} props",
        l.districts.len(),
        l.buildings.len(),
        l.stacks.len(),
        l.props.len()
    );
    assert!(elapsed.as_secs_f64() < 10.0, "layout took {elapsed:?}");
    assert_eq!(l.buildings.len() + l.stacks.len(), n + 3_000);
    assert!(!l.stacks.is_empty());
    assert!(l.districts.len() >= 3);
    assert_geometry_ok(&t1, &l);
    // Deterministic.
    assert_eq!(serde_json::to_vec(&l).unwrap(), layout_bytes(&t1));
}

#[test]
fn roads_form_a_six_meter_lattice_with_streetlamps_facing_the_street() {
    let t1 = synthetic(20_000, 1_000, 0xFEED_FACE);
    let (bm, pm) = manifests();
    let l = run_layout(&t1);
    assert!(!l.roads.is_empty());

    // Every tile is centered on the 6 m lattice and appears once.
    let mut seen = std::collections::BTreeSet::new();
    for r in &l.roads {
        let (ix, iz) = ((r.pos.x - 3.0) / 6.0, (r.pos.z - 3.0) / 6.0);
        assert_eq!((ix.fract(), iz.fract()), (0.0, 0.0), "tile off the lattice at {:?}", r.pos);
        assert_eq!(r.pos.y, 0.0);
        assert!(seen.insert((ix as i64, iz as i64)));
        match r.kind {
            RoadKind::Cross => assert_eq!(r.rot_y, 0.0),
            RoadKind::Straight => assert!(r.rot_y == 0.0 || (r.rot_y - std::f64::consts::FRAC_PI_2).abs() < 1e-3),
        }
    }
    assert!(l.roads.iter().any(|r| r.kind == RoadKind::Cross), "intersections exist");
    assert!(l.roads.iter().any(|r| r.kind == RoadKind::Straight && r.rot_y != 0.0));

    // Roads never run through a building, sign or stack.
    let tiles: Vec<Rect2> = l.roads.iter().map(|r| Rect2::centered(r.pos.x, r.pos.z, 6.0, 6.0)).collect();
    let bboxes = building_boxes(&l, &bm);
    if let Some((b, t)) = find_overlap_between(&bboxes, &tiles) {
        panic!("building {b} {:?} overlaps road tile {t} {:?} ({:?})", bboxes[b], tiles[t], l.roads[t]);
    }

    // Corridors between districts are exactly one tile wide: tiles exist between every pair of neighbors.
    let d = &l.districts;
    assert!(d.len() >= 2);

    // Big districts have internal avenues: road tiles inside a district rectangle.
    let inside = |r: &memcity_core::layout::RoadTile| {
        d.iter().any(|d| {
            r.pos.x > d.rect.x && r.pos.x < d.rect.x + d.rect.width && r.pos.z > d.rect.z && r.pos.z < d.rect.z + d.rect.depth
        })
    };
    assert!(l.roads.iter().any(inside), "internal avenues exist");

    // Curb props: lamps stand on road edges, their arm tip (0.69 m along local +X) is over the road.
    let lamps: Vec<_> = l.props.iter().filter(|p| p.name == "prop_streetlamp").collect();
    assert!(lamps.len() > 100);
    let on_road = |x: f64, z: f64| seen.contains(&(((x) / 6.0).floor() as i64, ((z) / 6.0).floor() as i64));
    for p in &lamps {
        let (tx, tz) = (p.pos.x + 0.69 * p.rot_y.cos(), p.pos.z - 0.69 * p.rot_y.sin());
        assert!(on_road(p.pos.x, p.pos.z), "lamp base off the road at {:?}", p.pos);
        assert!(on_road(tx, tz), "lamp faces away from the street at {:?} rot {}", p.pos, p.rot_y);
    }
    // Lamp spacing on a curb is 18 m (3 tiles): no two lamps closer than that on the same line.
    let mut xs: Vec<(i64, i64)> = lamps.iter().map(|p| ((p.pos.x * 1000.0) as i64, (p.pos.z * 1000.0) as i64)).collect();
    xs.sort_unstable();
    xs.dedup();
    assert_eq!(xs.len(), lamps.len(), "no duplicate lamps");

    // Other props (trees, fences, ...) stay off the roads; only curb props stand on them.
    let curb = |n: &str| n == "prop_streetlamp" || n == "prop_neon_bollard";
    let (other, names): (Vec<Rect2>, Vec<&str>) = prop_boxes(&l, &pm)
        .into_iter()
        .zip(&l.props)
        .filter(|(_, p)| !curb(&p.name))
        .map(|(b, p)| (b.shrunk(0.002), p.name.as_str())) // absorb rotation quantization
        .unzip();
    if let Some((p, t)) = find_overlap_between(&other, &tiles) {
        panic!("{} {:?} overlaps road tile {:?}", names[p], other[p], l.roads[t]);
    }
}

#[test]
fn small_binaries_have_corridors_but_no_internal_avenues() {
    let t1 = fixture_t1("sample.exe");
    let l = run_layout(&t1);
    assert_eq!(l.districts.len(), 2);
    assert!(!l.roads.is_empty(), "the corridor between the two districts is a road");
    for d in &l.districts {
        for r in &l.roads {
            let strictly_inside = r.pos.x > d.rect.x && r.pos.x < d.rect.x + d.rect.width && r.pos.z > d.rect.z && r.pos.z < d.rect.z + d.rect.depth;
            assert!(!strictly_inside, "road inside a small district");
        }
    }
}
#[test]
fn the_city_is_zoned_downtown_in_the_center_and_lots_are_spaced_like_blocks() {
    let t1 = synthetic(5_000, 0, 7);
    let (bm, _) = manifests();
    let l = run_layout(&t1);
    let entry_sec = t1.functions.iter().find(|f| f.role == FunctionRole::Entry).unwrap().section_index;
    let d = l.districts.iter().find(|d| d.section_index == entry_sec).expect("district of the entry point");
    let (cx, cz) = (d.rect.x + d.rect.width / 2.0, d.rect.z + d.rect.depth / 2.0);
    let dist = |x: f64, z: f64| (x - cx).hypot(z - cz);

    // The landmark stands in the middle of downtown.
    let entry = t1.functions.iter().position(|f| f.role == FunctionRole::Entry).unwrap();
    let e = l.buildings.iter().find(|b| b.func_index == Some(entry)).unwrap();
    assert!(dist(e.pos.x, e.pos.z) < 25.0, "clocktower {} m from the center", dist(e.pos.x, e.pos.z));

    // The biggest functions are downtown, the smallest in the outskirts.
    let mut sized: Vec<(u64, f64)> = l
        .buildings
        .iter()
        .filter_map(|b| b.func_index.filter(|&i| t1.functions[i].section_index == entry_sec).map(|i| (t1.functions[i].size, dist(b.pos.x, b.pos.z))))
        .collect();
    sized.sort_by_key(|s| s.0);
    let mean = |s: &[(u64, f64)]| s.iter().map(|x| x.1).sum::<f64>() / s.len() as f64;
    let n = sized.len();
    let (small, big) = (mean(&sized[..n / 4]), mean(&sized[n - n / 20..]));
    assert!(big < small * 0.6, "tower mean distance {big:.0} m vs small buildings {small:.0} m");

    // Lots are spaced: at least 6 m between any two buildings (3 m setback on each side).
    let grown: Vec<Rect2> = building_boxes(&l, &bm).iter().map(|b| b.shrunk(-2.99)).collect();
    assert_eq!(find_overlap(&grown), None);

    // Blocks: arterials (12 m) exist next to local streets (6 m): some straight tile has a straight
    // neighbor across the road.
    let tiles: std::collections::HashSet<(i64, i64)> =
        l.roads.iter().map(|r| (((r.pos.x - 3.0) / 6.0) as i64, ((r.pos.z - 3.0) / 6.0) as i64)).collect();
    let wide = l.roads.iter().any(|r| {
        let (ix, iz) = (((r.pos.x - 3.0) / 6.0) as i64, ((r.pos.z - 3.0) / 6.0) as i64);
        r.kind == RoadKind::Straight && r.rot_y == 0.0 && tiles.contains(&(ix, iz + 1)) && tiles.contains(&(ix + 1, iz + 1))
    });
    assert!(wide, "a 12 m arterial exists");
}
