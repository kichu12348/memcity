// Feature: memcity, Property 9: Coordinate quantization
mod common;

use common::*;
use proptest::prelude::*;

fn q(v: f64) -> bool {
    v.is_finite() && (v * 1000.0).round() / 1000.0 == v
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    #[test]
    fn every_coordinate_and_dimension_is_a_multiple_of_a_millimeter(t1 in arb_tier1()) {
        let l = run_layout(&t1);
        for d in &l.districts {
            prop_assert!(q(d.rect.x) && q(d.rect.z) && q(d.rect.width) && q(d.rect.depth), "{:?}", d.rect);
        }
        for b in &l.buildings {
            prop_assert!(q(b.pos.x) && q(b.pos.y) && q(b.pos.z) && q(b.rot_y), "{:?}", b);
        }
        for s in &l.stacks {
            prop_assert!(q(s.base.x) && q(s.base.y) && q(s.base.z), "{:?}", s);
        }
        for p in &l.props {
            prop_assert!(q(p.pos.x) && q(p.pos.y) && q(p.pos.z) && q(p.rot_y), "{:?}", p);
        }
    }
}

#[test]
fn quantize_helper_rounds_to_millimeters() {
    use memcity_core::layout::quantize;
    assert_eq!(quantize(1.23449), 1.234);
    assert_eq!(quantize(1.2345), 1.235);
    assert_eq!(quantize(-0.0004), 0.0);
    assert!(q(quantize(std::f64::consts::PI)));
}
