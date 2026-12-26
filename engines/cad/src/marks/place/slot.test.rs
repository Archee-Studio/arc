use arc_solid::{Box3, V3};
use proptest::prelude::*;

use super::{anchor, is_slot_fit};
use crate::camera::Camera;
use crate::flat::{Box2, P2};
use crate::marks::place::{Frame, annotate_assembly};
use crate::marks::{Base, Size};
use crate::paper::{Dim, Item};

#[test]
fn detects_keyway_width_tolerance_labels() {
    assert!(is_slot_fit("28 N9/h9"));
    assert!(is_slot_fit("28 JS9/h9"));
    assert!(is_slot_fit("20 P9/h9"));
    assert!(is_slot_fit("14 N9"));
    assert!(!is_slot_fit("\u{2300}70 k6"));
    assert!(!is_slot_fit("\u{2300}105 H7/k6"));
    assert!(!is_slot_fit("120"));
}

#[test]
fn anchor_pulls_drifted_keyway_dim_back_to_own_witness_midpoint() {
    let area = Box2 {
        low: P2::new(0.0, 0.0),
        high: P2::new(500.0, 300.0),
    };
    let mut items = vec![Item::Dim(Dim {
        a: P2::new(100.0, 120.0),
        b: P2::new(128.0, 120.0),
        line: P2::new(100.0, 140.0),
        turn: 0.0,
        label: "28 N9/h9".to_owned(),
        value: 28.0,
        bare: false,
        slide: 187.0,
        spot: None,
        layer: None,
    })];
    anchor(&mut items, area, &[]);
    let Item::Dim(dim) = &items[0] else {
        panic!("expected dim");
    };
    let mid_x = 114.0;
    let other_shaft_x = 301.0;
    let placed_x = dim.words().at.x;
    assert!(
        (placed_x - mid_x).abs() < (placed_x - other_shaft_x).abs(),
        "placed_x={placed_x} drifted toward other shaft {other_shaft_x}"
    );
}

#[test]
fn anchor_never_pulls_clean_slot_fit_onto_hatch() {
    use crate::paper::Hatch;
    use std::f64::consts::FRAC_PI_4;

    let area = Box2 {
        low: P2::new(0.0, 0.0),
        high: P2::new(500.0, 300.0),
    };
    let mut items = vec![Item::Dim(Dim {
        a: P2::new(100.0, 120.0),
        b: P2::new(122.0, 120.0),
        line: P2::new(100.0, 140.0),
        turn: 0.0,
        label: "22 JS9/h9".to_owned(),
        value: 22.0,
        bare: false,
        slide: 120.0,
        spot: None,
        layer: None,
    })];
    let hatch = Item::Hatch(Hatch {
        loops: vec![vec![
            (P2::new(70.0, 100.0), 0.0),
            (P2::new(160.0, 100.0), 0.0),
            (P2::new(160.0, 180.0), 0.0),
            (P2::new(70.0, 180.0), 0.0),
        ]],
        turn: FRAC_PI_4,
        gap: 4.0,
        cross: false,
        phase: 0.0,
        origin: P2::default(),
    });
    let before_x = match &items[0] {
        Item::Dim(dim) => dim.words().at.x,
        _ => panic!("expected dim"),
    };
    anchor(&mut items, area, &[hatch]);
    let Item::Dim(dim) = &items[0] else {
        panic!("expected dim");
    };
    assert!(
        (dim.words().at.x - before_x).abs() < 1e-6,
        "anchor pulled clean fit back onto hatch: {} -> {}",
        before_x,
        dim.words().at.x
    );
}

proptest! {
    #[test]
    fn separated_keyed_shafts_keep_each_keyway_label_closer_to_own_witness(
        x1 in 40.0_f64..=120.0,
        gap in 80.0_f64..=240.0,
        w1 in 6.0_f64..=36.0,
        w2 in 6.0_f64..=36.0,
        fit_idx in 0_usize..3,
    ) {
        let x2 = x1 + gap;
        let fit = ["N9/h9", "JS9/h9", "P9/h9"][fit_idx];
        let frame = Frame {
            camera: Camera::named("front").unwrap(),
            scale: 1.0,
            turn: 0.0,
        };
        let area = Box2 {
            low: P2::new(0.0, 0.0),
            high: P2::new(x2 + 80.0, 200.0),
        };
        let make_key = |cx: f64, w: f64, z: f64| Size::Span {
            a: V3::new(cx - w * 0.5, 0.0, z),
            b: V3::new(cx + w * 0.5, 0.0, z),
            around: Box3 {
                low: V3::new(cx - w, -20.0, z - 15.0),
                high: V3::new(cx + w, 20.0, z + 15.0),
            },
            label: format!("{w:.0} {fit}"),
            value: w,
            cut: true,
            base: Base::default(),
        };
        let k1 = make_key(x1, w1, 100.0);
        let k2 = make_key(x2, w2, 100.0);
        let items = annotate_assembly(&frame, (area, 10.0), &[], &[&k1, &k2], &[]);
        let dims: Vec<&Dim> = items
            .iter()
            .filter_map(|item| match item {
                Item::Dim(d) if is_slot_fit(&d.label) => Some(d),
                _ => None,
            })
            .collect();
        prop_assert_eq!(dims.len(), 2);
        for dim in dims {
            let (p, q) = dim.ends();
            let own_mid = f64::midpoint(p.x, q.x);
            let other = if (own_mid - x1).abs() < (own_mid - x2).abs() {
                x2
            } else {
                x1
            };
            let label_x = dim.words().at.x;
            prop_assert!(
                (label_x - own_mid).abs() < (label_x - other).abs(),
                "label_x={label_x} own_mid={own_mid} other={other} dim={dim:?}"
            );
        }
    }
}

#[test]
fn slot_fit_text_pulls_clear_of_solid_outline() {
    use crate::clash::{Plate, Rule};
    use crate::flat::{Ink, Path2, Stroke};

    let frame = Frame {
        camera: Camera::named("top").unwrap(),
        scale: 1.0,
        turn: 0.0,
    };
    let area = Box2 {
        low: P2::new(20.0, 20.0),
        high: P2::new(140.0, 120.0),
    };
    let slot = Size::Span {
        a: V3::new(62.0, 60.0, 0.0),
        b: V3::new(98.0, 60.0, 0.0),
        around: Box3 {
            low: V3::new(62.0, 50.0, -5.0),
            high: V3::new(98.0, 70.0, 5.0),
        },
        label: "36 JS9/h9".to_owned(),
        value: 36.0,
        cut: true,
        base: Base::default(),
    };
    let outline = Item::Stroke(Stroke {
        ink: Ink::Outline,
        path: Path2::Line(P2::new(40.0, 60.0), P2::new(120.0, 60.0)),
    });
    let items = annotate_assembly(
        &frame,
        (area, 10.0),
        &[],
        &[&slot],
        std::slice::from_ref(&outline),
    );
    let Item::Dim(placed) = items
        .iter()
        .find(|item| matches!(item, Item::Dim(d) if d.label == "36 JS9/h9"))
        .expect("expected slot fit dim")
    else {
        panic!("expected dim");
    };
    let plate = Plate::new(&placed.words());
    let rule = Rule {
        a: P2::new(40.0, 60.0),
        b: P2::new(120.0, 60.0),
        ink: Ink::Outline,
    };
    assert!(
        plate.span(&rule, -0.5).is_none(),
        "slot fit text stayed on solid outline: {placed:?}"
    );
}
