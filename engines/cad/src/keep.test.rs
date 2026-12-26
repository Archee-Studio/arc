use arc_solid::{Body, Leaf, Outline, Pose, Shape, V3};

use super::{auto_sliced, axis, kept, sunk};
use crate::sight::Plane;

fn bar(size: [f64; 3], at: V3) -> Body {
    let [x, y, z] = size.map(|size| size / 2.0);
    let outline = Outline::polygon(&[(-y, -z), (y, -z), (y, z), (-y, z)]);
    let shape = Shape::Extrude {
        outline,
        length: 2.0 * x,
    };
    Body {
        path: "bar".to_owned(),
        leaves: vec![Leaf::new("bar", shape, Pose::shift(at))],
    }
}

#[test]
fn a_piece_stays_whole_only_where_the_cut_runs_along_it() {
    let flat = [
        bar([8.0, 30.0, 10.0], V3::new(-4.0, 0.0, 0.0)),
        bar([8.0, 30.0, 29.0], V3::new(-4.0, 0.0, 0.0)),
    ];
    let cut = |toward: V3| {
        let at = V3::default();
        kept(&flat, &[true, true], Some(Plane { at, toward }))
    };
    assert_eq!(cut(V3::X), [true, false]);
    assert_eq!(cut(V3::Y), [false, true]);
    assert_eq!(cut(V3::Z), [true, true]);
}

#[test]
fn a_piece_is_sunk_when_it_shares_the_room_of_a_slot() {
    let host = bar([100.0, 40.0, 40.0], V3::default());
    let inside = bar([20.0, 8.0, 8.0], V3::new(30.0, 0.0, 20.0));
    let above = bar([20.0, 8.0, 8.0], V3::new(30.0, 0.0, 24.0));
    assert!(sunk(&inside, &host));
    assert!(!sunk(&above, &host));
}

#[test]
fn kept_drops_floating_bodies_cleared_by_section_plane() {
    let crossing = bar([60.0, 20.0, 40.0], V3::default());
    let behind = bar([60.0, 20.0, 20.0], V3::new(0.0, 0.0, -50.0));
    let cleared = bar([60.0, 20.0, 20.0], V3::new(0.0, 0.0, 80.0));
    let seated_key = bar([20.0, 8.0, 8.0], V3::new(0.0, 0.0, 20.0));
    let bodies = [crossing, behind, cleared, seated_key];
    let plane = Plane {
        at: V3::default(),
        toward: V3::Z,
    };
    assert_eq!(
        kept(&bodies, &[true, true, true, true], Some(plane)),
        [true, true, false, true]
    );
}

fn turned(outline: Outline, pose: Pose) -> Body {
    let shape = Shape::Turn {
        outline,
        sweep: std::f64::consts::TAU,
    };
    Body {
        path: "pin".to_owned(),
        leaves: vec![Leaf::new("pin", shape, pose)],
    }
}

#[test]
fn square_turned_pin_hatches_on_perpendicular_cut_and_stays_whole_lengthwise() {
    let outline = Outline::polygon(&[(0.0, 0.0), (10.0, 0.0), (10.0, 5.0), (0.0, 5.0)]);
    let pin = turned(outline, Pose::new(V3::default(), V3::Z, V3::X));
    let perp = Plane {
        at: V3::new(0.0, 0.0, 5.0),
        toward: V3::Z,
    };
    let along = Plane {
        at: V3::new(0.0, 0.0, 5.0),
        toward: V3::Y,
    };
    assert_eq!(
        kept(std::slice::from_ref(&pin), &[true], Some(perp)),
        [false]
    );
    assert_eq!(
        kept(std::slice::from_ref(&pin), &[true], Some(along)),
        [true]
    );
}

#[test]
fn bolt_and_taper_pin_hatch_across_and_stay_whole_along_axis() {
    let bolt = Body {
        path: "bolt".to_owned(),
        leaves: vec![
            Leaf::new(
                "bolt.head",
                Shape::Extrude {
                    outline: Outline::polygon(&[
                        (10.39, 0.0),
                        (5.2, 9.0),
                        (-5.2, 9.0),
                        (-10.39, 0.0),
                        (-5.2, -9.0),
                        (5.2, -9.0),
                    ]),
                    length: 7.5,
                },
                Pose::new(V3::default(), V3::Z, V3::X),
            ),
            Leaf::new(
                "bolt.shank",
                Shape::Turn {
                    outline: Outline::polygon(&[(0.0, 0.0), (45.0, 0.0), (45.0, 6.0), (0.0, 6.0)]),
                    sweep: std::f64::consts::TAU,
                },
                Pose::new(V3::new(0.0, 0.0, 7.5), V3::Z, V3::X),
            ),
        ],
    };
    let taper_pin = turned(
        Outline::polygon(&[(0.0, 0.0), (40.0, 0.0), (40.0, 5.0), (0.0, 5.8)]),
        Pose::new(V3::default(), V3::Z, V3::X),
    );
    let perp_pos = Plane {
        at: V3::new(0.0, 0.0, 20.0),
        toward: V3::Z,
    };
    let perp_neg = Plane {
        at: V3::new(0.0, 0.0, 20.0),
        toward: -V3::Z,
    };
    let along = Plane {
        at: V3::new(0.0, 0.0, 20.0),
        toward: V3::Y,
    };
    let pair = [bolt, taper_pin];
    assert_eq!(kept(&pair, &[true, true], Some(perp_pos)), [false, false]);
    assert_eq!(kept(&pair, &[true, true], Some(perp_neg)), [false, false]);
    assert_eq!(kept(&pair, &[true, true], Some(along)), [true, true]);
}

#[test]
fn revolved_sphere_keeps_no_axis() {
    let sphere = turned(Outline::circle(5.0, 0.0, 5.0), Pose::default());
    assert_eq!(axis(&sphere), None);
}

#[test]
fn auto_sliced_opens_whole_host_for_off_axis_key_and_cut_feature_only() {
    let mut shaft = turned(
        Outline::polygon(&[(-60.0, 0.0), (60.0, 0.0), (60.0, 15.0), (-60.0, 15.0)]),
        Pose::default(),
    );
    shaft.path = "asm.shaft".to_owned();
    let mut key = bar([30.0, 8.0, 8.0], V3::new(-50.0, 0.0, 15.0));
    key.path = "asm.key".to_owned();
    let mut collar = turned(
        Outline::polygon(&[(-10.0, 14.0), (10.0, 14.0), (10.0, 35.0), (-10.0, 35.0)]),
        Pose::default(),
    );
    collar.path = "asm.collar".to_owned();
    let bodies = [shaft, key, collar];
    assert_eq!(
        auto_sliced(&bodies, &[true, true, true], "asm.key"),
        [true, false, false]
    );
    assert_eq!(
        auto_sliced(&bodies, &[true, true, true], "asm.shaft.slot"),
        [true, false, false]
    );
    assert_eq!(
        auto_sliced(&bodies, &[true, true, true], "asm.shaft"),
        [false, false, false]
    );
    assert_eq!(
        auto_sliced(&bodies, &[false, true, true], "asm.key"),
        [false, false, false]
    );
}
