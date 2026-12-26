use super::Cache;
use super::Source;
use super::fallback;
use arc_solid::{Body, Leaf, Outline, Pose, Shape, V3, overlap};

const CACHED: Source = Source {
    left_fresh: false,
    right_fresh: false,
};

fn plate_600() -> Body {
    let shape = Shape::Extrude {
        outline: Outline::polygon(&[
            (-300.0, -300.0),
            (300.0, -300.0),
            (300.0, 300.0),
            (-300.0, 300.0),
        ]),
        length: 10.0,
    };
    Body {
        path: "rig.plate".to_owned(),
        leaves: vec![Leaf::new("rig.plate.body", shape, Pose::default())],
    }
}

fn pin_8(x_start: f64, y: f64, z: f64, length: f64) -> Body {
    let shape = Shape::Turn {
        outline: Outline::polygon(&[(0.0, 0.0), (length, 0.0), (length, 4.0), (0.0, 4.0)]),
        sweep: std::f64::consts::TAU,
    };
    Body {
        path: "rig.pin".to_owned(),
        leaves: vec![Leaf::new(
            "rig.pin.body",
            shape,
            Pose::shift(V3::new(x_start, y, z)),
        )],
    }
}

#[test]
fn fallback_catches_thin_pin_missed_by_ruling_grid() {
    let plate = plate_600();
    let pin = pin_8(-300.0, 0.0, 0.0, 600.0);
    assert_eq!(overlap(&plate, &pin, 0.05), None);
    let cache = Cache::new(2);
    let hit = fallback((0, &plate), (1, &pin), &cache, 0.05, CACHED);
    assert!(hit.is_some(), "mesh fallback must catch the piercing pin");
    let at = hit.unwrap_or_default();
    assert!((at.x - 5.0).abs() < 0.5, "{at:?}");
    assert!(at.y.abs() < 0.5 && at.z.abs() < 0.5, "{at:?}");
}

#[test]
fn fallback_ignores_touching_pin_with_zero_overlap() {
    let plate = plate_600();
    let touching = pin_8(10.0, 0.0, 0.0, 600.0);
    assert_eq!(overlap(&plate, &touching, 0.05), None);
    let cache = Cache::new(2);
    assert_eq!(
        fallback((0, &plate), (1, &touching), &cache, 0.05, CACHED),
        None
    );
}

#[test]
fn clipped_fallback_reports_point_in_world_frame_despite_distant_leaf() {
    let mut plate = plate_600();
    let distant = Shape::Extrude {
        outline: Outline::polygon(&[(-10.0, -10.0), (10.0, -10.0), (10.0, 10.0), (-10.0, 10.0)]),
        length: 10.0,
    };
    plate.leaves.push(Leaf::new(
        "rig.plate.far",
        distant,
        Pose::shift(V3::new(-900.0, -900.0, -900.0)),
    ));
    let pin = pin_8(-300.0, 0.0, 0.0, 600.0);
    let cache = Cache::new(2);
    let hit = fallback((0, &plate), (1, &pin), &cache, 0.05, CACHED)
        .expect("clipped fallback must still detect piercing pin");
    assert!(plate.contains(hit), "hit {hit:?} must lie inside plate");
    assert!(pin.contains(hit), "hit {hit:?} must lie inside pin");
    assert!(
        (hit.x - 5.0).abs() < 1.0 && hit.y.abs() < 1.0 && hit.z.abs() < 1.0,
        "{hit:?}"
    );
}

#[test]
fn leaf_skin_fallback_skips_shaft_passing_through_bore_cut() {
    let mut plate = plate_600();
    let bore = Shape::Turn {
        outline: Outline::polygon(&[(-5.0, 0.0), (15.0, 0.0), (15.0, 5.0), (-5.0, 5.0)]),
        sweep: std::f64::consts::TAU,
    };
    plate
        .leaves
        .push(Leaf::new("rig.plate.bore", bore, Pose::default()).hole());
    let shaft = pin_8(-200.0, 0.0, 0.0, 400.0);
    let cache = Cache::new(2);
    assert_eq!(
        fallback((0, &plate), (1, &shaft), &cache, 0.05, CACHED),
        None
    );
    let hitting = pin_8(-200.0, 2.0, 0.0, 400.0);
    let cache2 = Cache::new(2);
    assert!(
        fallback((0, &plate), (1, &hitting), &cache2, 0.05, CACHED).is_some(),
        "offset shaft colliding with bore wall must still be caught"
    );
}

fn whole_reference_fallback(a: &Body, b: &Body, allowed: f64) -> bool {
    let (Some(ba), Some(bb)) = (a.bounds(), b.bounds()) else {
        return false;
    };
    if !ba.meets(&bb, -allowed) || !super::solids_meet(a, b) {
        return false;
    }
    let Some(common) = ba.overlap(&bb, 0.0) else {
        return false;
    };
    let depth = allowed * 0.5;
    let pad = allowed + super::detail(a).sag.max(super::detail(b).sag);
    let la = super::clipped(a, common, pad);
    let lb = super::clipped(b, common, pad);
    match arc_mesh::shared((&la, &[]), (&lb, &[]), super::pair_detail(&la, &lb)) {
        Ok(weight) => {
            let thickness = 2.0 * weight.volume / weight.area.max(1e-12);
            weight.volume > allowed.powi(3) && thickness > depth
        }
        Err(_) => false,
    }
}

proptest::proptest! {
    #![proptest_config(proptest::prelude::ProptestConfig {
        cases: 24,
        failure_persistence: None,
        rng_seed: proptest::test_runner::RngSeed::Fixed(0x434c_5348),
        ..proptest::prelude::ProptestConfig::default()
    })]

    #[test]
    fn leaf_skin_fallback_agrees_with_csg_intersection_across_bored_plates_and_pins(
        bore_r in 3.0_f64..8.0,
        pin_y in -12.0_f64..12.0,
        pin_z in -12.0_f64..12.0,
        pin_r in 1.5_f64..4.0,
    ) {
        let mut plate = plate_600();
        let bore = Shape::Turn {
            outline: Outline::polygon(&[(-5.0, 0.0), (15.0, 0.0), (15.0, bore_r), (-5.0, bore_r)]),
            sweep: std::f64::consts::TAU,
        };
        plate
            .leaves
            .push(Leaf::new("rig.plate.bore", bore, Pose::default()).hole());
        let pin_shape = Shape::Turn {
            outline: Outline::polygon(&[(0.0, 0.0), (200.0, 0.0), (200.0, pin_r), (0.0, pin_r)]),
            sweep: std::f64::consts::TAU,
        };
        let pin = Body {
            path: "rig.pin".to_owned(),
            leaves: vec![Leaf::new(
                "rig.pin.body",
                pin_shape,
                Pose::shift(V3::new(-100.0, pin_y, pin_z)),
            )],
        };
        let clearance = (bore_r - pin_y.hypot(pin_z) - pin_r).abs();
        proptest::prop_assume!(clearance > 0.25);
        let cache = Cache::new(2);
        let fast_hit = fallback((0, &plate), (1, &pin), &cache, 0.05, CACHED).is_some();
        let ref_hit = whole_reference_fallback(&plate, &pin, 0.05);
        proptest::prop_assert_eq!(fast_hit, ref_hit);
    }
}
