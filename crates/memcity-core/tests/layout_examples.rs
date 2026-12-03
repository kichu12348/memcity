//! Task 6.19: layout example tests on the fixtures and on synthetic data.
mod common;

use common::*;
use memcity_core::layout::{layout, stack, Layout, AVENUE_WIDTH, RUIN_SIZE_THRESHOLD, STACK_THRESHOLD};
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

    // Archetypes per fixture function.
    let want = [
        ("landmark_clocktower", pe::ENTRY_ADDR),
        ("house", pe::MAIN_ADDR),
        ("shack", pe::RUST_ADDR),
        ("shack", pe::CPP_ADDR),
        ("gate", pe::EXPORT_ADDR),
        ("ruin_small", pe::RUIN_SMALL_ADDR),
        ("ruin_tall", pe::RUIN_TALL_ADDR),
    ];
    for (id, addr) in want {
        let fi = t1.function_index_by_addr(addr).unwrap();
        assert_eq!(archetype_of(&l, fi), Some(id), "{addr:#x}");
    }
    assert!(l.stacks.is_empty());

    // Signs: one per string, in the .rdata district.
    let signs: Vec<_> = l.buildings.iter().filter(|b| b.archetype == "sign").collect();
    assert_eq!(signs.len(), t1.strings.len());
    assert_eq!(signs.iter().map(|b| b.string_index).collect::<Vec<_>>(), vec![Some(0), Some(1)]);
    assert!(signs.iter().all(|b| b.func_index.is_none() && b.y_scale == 1.0));

    // Lit fractions follow the entropy formula; ruins are dark.
    for (i, f) in t1.functions.iter().enumerate() {
        let b = l.buildings.iter().find(|b| b.func_index == Some(i)).unwrap();
        if f.role == FunctionRole::Ruin {
            assert!(b.lit_fraction <= 0.10);
        } else {
            assert_eq!(b.lit_fraction, (0.15 + (f.entropy / 8.0) * 0.80).clamp(0.15, 0.95));
        }
        assert_eq!(b.y_scale, 1.0);
        assert_eq!(b.rot_y, 0.0);
    }

    // Props.
    assert_eq!(count(&l, "prop_pumpkin"), 8, "4 around the clocktower and 4 around the gate");
    assert_eq!(count(&l, "prop_tombstone"), 2, "one per ruin");
    assert!(count(&l, "prop_wisp") >= 2);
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
    let fi = t1.function_index_by_addr(elf::RUIN_TALL_ADDR).unwrap();
    assert_eq!(archetype_of(&l, fi), Some("ruin_tall"));
    assert_eq!(count(&l, "prop_pumpkin"), 4);
    assert_eq!(count(&l, "prop_tombstone"), 2);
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
fn archetype_mapping_at_every_size_bucket_boundary() {
    let cases: &[(u64, &str)] = &[
        (0, "shack"),
        (63, "shack"),
        (64, "house"),
        (255, "house"),
        (256, "shop_row"),
        (1023, "shop_row"),
        (1024, "apartment_block"),
        (4095, "apartment_block"),
        (4096, "office_tower"),
        (16_383, "office_tower"),
        (16_384, "skyscraper"),
        (65_535, "skyscraper"),
        (65_536, "mega_tower"),
        (STACK_THRESHOLD - 1, "mega_tower"),
    ];
    let mut fs: Vec<_> = cases
        .iter()
        .enumerate()
        .map(|(i, (size, _))| func(0x1000 + i as u64 * 0x10, *size, FunctionRole::Function, 3.0, 0))
        .collect();
    // Role-driven archetypes ignore the size bucket.
    let base = 0x2000u64;
    fs.push(func(base, 5_000_000, FunctionRole::Entry, 3.0, 0));
    fs.push(func(base + 0x10, 0, FunctionRole::Export, 3.0, 0));
    fs.push(func(base + 0x20, RUIN_SIZE_THRESHOLD - 1, FunctionRole::Ruin, 3.0, 0));
    fs.push(func(base + 0x30, RUIN_SIZE_THRESHOLD, FunctionRole::Ruin, 3.0, 0));
    fs.push(func(base + 0x40, 10_000_000, FunctionRole::Ruin, 3.0, 0));
    fs.push(func(base + 0x50, STACK_THRESHOLD, FunctionRole::Function, 3.0, 0));
    let t1 = tier1(vec![section(".text", 0x1000, 0x10_0000, SectionType::Code)], fs, vec![]);
    let l = run_layout(&t1);
    for (i, (size, id)) in cases.iter().enumerate() {
        let fi = t1.function_index_by_addr(0x1000 + i as u64 * 0x10).unwrap();
        assert_eq!(archetype_of(&l, fi), Some(*id), "size {size}");
    }
    let id_at = |off: u64| archetype_of(&l, t1.function_index_by_addr(base + off).unwrap());
    assert_eq!(id_at(0), Some("landmark_clocktower"));
    assert_eq!(id_at(0x10), Some("gate"));
    assert_eq!(id_at(0x20), Some("ruin_small"));
    assert_eq!(id_at(0x30), Some("ruin_tall"));
    assert_eq!(id_at(0x40), Some("ruin_tall"));
    assert_eq!(id_at(0x50), None, "size 262144 is a stacked building, not a single building");
    assert_eq!(l.stacks.len(), 1);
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
    let fs = vec![
        func(0x1000, 100, FunctionRole::Function, 0.0, 0),
        func(0x1010, 100, FunctionRole::Function, 4.0, 0),
        func(0x1020, 100, FunctionRole::Function, 8.0, 0),
        func(0x1030, 100, FunctionRole::Ruin, 8.0, 0),
        func(0x1040, 100, FunctionRole::Export, 8.0, 0),
    ];
    let t1 = tier1(vec![section(".text", 0x1000, 0x1000, SectionType::Code)], fs, vec![]);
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
    let t1 = fixture_t1("sample.exe");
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
