//! Task 6.1: the real asset manifests deserialize and match the documented values (read-only inputs).
use memcity_core::manifest::{BuildingManifest, PropsManifest};

const BUILDINGS: &str = include_str!("../../../assets/buildings/manifest.json");
const PROPS: &str = include_str!("../../../assets/props/manifest.json");

#[test]
fn building_manifest_deserializes() {
    let m = BuildingManifest::from_json(BUILDINGS).expect("buildings manifest");
    assert_eq!(m.units, "meters");
    assert_eq!(m.gltf_up_axis, "Y");
    assert_eq!(m.stack_step, 2.0);
    assert_eq!(m.assets.len(), 15);
    for id in [
        "shack", "house", "shop_row", "apartment_block", "office_tower", "skyscraper", "mega_tower", "tier_base",
        "tier_mid", "tier_roof", "landmark_clocktower", "gate", "sign", "ruin_small", "ruin_tall",
    ] {
        let a = m.asset(id).unwrap_or_else(|| panic!("missing asset {id}"));
        assert_eq!(a.file, format!("{id}.glb"));
        assert!(a.bbox.width > 0.0 && a.bbox.depth > 0.0 && a.native_height > 0.0);
    }
    let ranges: Vec<_> = m
        .assets
        .iter()
        .filter(|a| a.role == "function")
        .map(|a| (a.id.as_str(), a.size_range_bytes.expect("function assets have sizeRangeBytes")))
        .collect();
    assert_eq!(
        ranges,
        vec![
            ("shack", (0, Some(64))),
            ("house", (64, Some(256))),
            ("shop_row", (256, Some(1024))),
            ("apartment_block", (1024, Some(4096))),
            ("office_tower", (4096, Some(16384))),
            ("skyscraper", (16384, Some(65536))),
            ("mega_tower", (65536, None)),
        ]
    );
    assert!(m.assets.iter().filter(|a| a.role != "function").all(|a| a.size_range_bytes.is_none()));
    let mega = m.asset("mega_tower").unwrap();
    assert_eq!((mega.bbox.width, mega.bbox.depth, mega.native_height), (10.0, 10.0, 36.0));
    let gate = m.asset("gate").unwrap();
    assert_eq!((gate.bbox.width, gate.bbox.depth), (6.0, 4.0));
    assert_eq!(m.asset("tier_roof").unwrap().native_height, 1.5);
}

#[test]
fn props_manifest_deserializes_and_is_selected_by_name() {
    let m = PropsManifest::from_json(PROPS).expect("props manifest");
    assert_eq!(m.up, "Y");
    assert_eq!(m.origin, "ground-center");
    assert_eq!(m.props.len(), 6);
    for name in ["prop_streetlamp", "prop_pumpkin", "prop_dead_tree", "prop_tombstone", "prop_iron_fence", "prop_wisp"] {
        let p = m.prop(name).unwrap_or_else(|| panic!("missing prop {name}"));
        assert_eq!(p.file, format!("{name}.glb"));
        assert!(p.footprint[0] > 0.0 && p.footprint[1] > 0.0);
    }
    assert_eq!(m.prop("prop_iron_fence").unwrap().footprint, [4.0, 0.25]);
    assert!(m.prop("nope").is_none());
}
