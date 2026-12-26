use arc_solid::V3;

use super::*;
use crate::camera::Camera;
use crate::flat::{Ink, Path2, Stroke};
use crate::marks::Size;
use crate::marks::place::{Frame, annotate};
use crate::paper::Item;

#[test]
fn interior_fit_in_wide_assembly_avoids_full_width_extension_lines() {
    let area = Box2 {
        low: P2::new(-250.0, -80.0),
        high: P2::new(250.0, 80.0),
    };
    let frame = Frame {
        camera: Camera::named("front").unwrap(),
        scale: 1.0,
        turn: 0.0,
    };
    let bore = Size::Round {
        from: V3::new(-40.0, 0.0, 0.0),
        to: V3::new(-34.0, 0.0, 0.0),
        r: 5.0,
        label: "\u{2300}10 H7/k6".to_owned(),
        value: 10.0,
        hole: true,
        at: None,
        twins: Vec::new(),
        path: "bore".to_owned(),
        own: true,
    };
    let other = Stroke {
        ink: Ink::Outline,
        path: Path2::Line(P2::new(-250.0, -80.0), P2::new(250.0, -80.0)),
    };
    let items = annotate(&frame, (area, 10.0), &[other], &[&bore], &[]);
    let dims: Vec<&Dim> = items
        .iter()
        .filter_map(|item| match item {
            Item::Dim(dim) => Some(dim),
            _ => None,
        })
        .collect();
    assert_eq!(dims.len(), 1, "{dims:?}");
    let max_ext = dims[0]
        .lines()
        .iter()
        .skip(1)
        .map(|(a, b)| (a.x - b.x).abs())
        .fold(0.0, f64::max);
    assert!(
        max_ext < 50.0,
        "extension line too long: {max_ext} in {:?}",
        dims[0].lines()
    );
    assert!(
        dims[0].line.x < 100.0 && dims[0].line.x > -150.0,
        "dim jumped to far edge: {:?}",
        dims[0].line
    );
}

#[test]
fn interior_fallback_stays_near_feature_even_when_hatched() {
    let area = Box2 {
        low: P2::new(-250.0, -80.0),
        high: P2::new(250.0, 80.0),
    };
    let frame = Frame {
        camera: Camera::named("front").unwrap(),
        scale: 1.0,
        turn: 0.0,
    };
    let bore = Size::Round {
        from: V3::new(-40.0, 0.0, 0.0),
        to: V3::new(-20.0, 0.0, 0.0),
        r: 20.0,
        label: "\u{2300}40 H7/k6".to_owned(),
        value: 40.0,
        hole: true,
        at: None,
        twins: Vec::new(),
        path: "bore".to_owned(),
        own: true,
    };
    let hatch = Item::Hatch(crate::paper::Hatch {
        loops: vec![vec![
            (P2::new(-100.0, -60.0), 0.0),
            (P2::new(100.0, -60.0), 0.0),
            (P2::new(100.0, 60.0), 0.0),
            (P2::new(-100.0, 60.0), 0.0),
        ]],
        turn: std::f64::consts::FRAC_PI_4,
        gap: 4.0,
        cross: false,
        phase: 0.0,
        origin: P2::default(),
    });
    let items = annotate(&frame, (area, 10.0), &[], &[&bore], &[hatch]);
    let dims: Vec<&Dim> = items
        .iter()
        .filter_map(|item| match item {
            Item::Dim(dim) => Some(dim),
            _ => None,
        })
        .collect();
    assert_eq!(dims.len(), 1, "{dims:?}");
    let max_ext = dims[0]
        .lines()
        .iter()
        .skip(1)
        .map(|(a, b)| (a.x - b.x).abs())
        .fold(0.0, f64::max);
    assert!(
        max_ext <= 40.0,
        "extension line too long: {max_ext} in {:?}",
        dims[0].lines()
    );
    assert!(
        dims[0].line.x < area.high.x,
        "dim jumped to far edge: {:?}",
        dims[0].line
    );
}

#[test]
fn only_side_forbids_far_opposite_boundary_on_wide_view() {
    let area = Box2 {
        low: P2::new(-250.0, -80.0),
        high: P2::new(250.0, 80.0),
    };
    let left_bore = Box2 {
        low: P2::new(-180.0, -20.0),
        high: P2::new(-160.0, 20.0),
    };
    assert_eq!(
        only_side(
            left_bore,
            area,
            (P2::new(-170.0, -20.0), P2::new(-170.0, 20.0)),
            6.0,
        ),
        Some(Side::Before)
    );
    let right_bore = Box2 {
        low: P2::new(160.0, -20.0),
        high: P2::new(180.0, 20.0),
    };
    assert_eq!(
        only_side(
            right_bore,
            area,
            (P2::new(170.0, -20.0), P2::new(170.0, 20.0)),
            6.0,
        ),
        Some(Side::Beside)
    );
    let small = Box2 {
        low: P2::new(0.0, 0.0),
        high: P2::new(40.0, 40.0),
    };
    let mid = Box2 {
        low: P2::new(15.0, 10.0),
        high: P2::new(25.0, 30.0),
    };
    assert_eq!(
        only_side(mid, small, (P2::new(20.0, 10.0), P2::new(20.0, 30.0)), 6.0),
        None
    );
}

#[test]
fn outer_profile_diameter_stays_on_exterior_lanes() {
    let area = Box2 {
        low: P2::new(-100.0, -244.5),
        high: P2::new(100.0, 244.5),
    };
    let frame = Frame {
        camera: Camera::named("front").unwrap(),
        scale: 1.0,
        turn: 0.0,
    };
    let root = Size::Round {
        from: V3::new(-50.0, 0.0, 0.0),
        to: V3::new(50.0, 0.0, 0.0),
        r: 233.26,
        label: "\u{2300}466.52".to_owned(),
        value: 466.52,
        hole: false,
        at: None,
        twins: Vec::new(),
        path: "rim".to_owned(),
        own: false,
    };
    let items = annotate(&frame, (area, 10.0), &[], &[&root], &[]);
    let dims: Vec<&Dim> = items
        .iter()
        .filter_map(|item| match item {
            Item::Dim(dim) => Some(dim),
            _ => None,
        })
        .collect();
    assert_eq!(dims.len(), 1, "{dims:?}");
    assert!(!dims[0].bare, "outer diameter should not draw bare inside");
    assert!(
        !inside(dims[0], area),
        "outer diameter should sit outside view: {:?} vs {area:?}",
        dims[0].line
    );
    let tip = Size::Round {
        from: V3::new(-50.0, 0.0, 0.0),
        to: V3::new(50.0, 0.0, 0.0),
        r: 244.5,
        label: "\u{2300}489.02".to_owned(),
        value: 489.02,
        hole: false,
        at: None,
        twins: Vec::new(),
        path: "tip".to_owned(),
        own: false,
    };
    let both = annotate(&frame, (area, 10.0), &[], &[&root, &tip], &[]);
    let sides: Vec<bool> = both
        .iter()
        .filter_map(|item| match item {
            Item::Dim(dim) => Some(dim.line.x < area.low.x),
            _ => None,
        })
        .collect();
    assert_eq!(sides.len(), 2, "{sides:?}");
    assert!(
        sides.contains(&true) && sides.contains(&false),
        "outer diameters should balance across left and right lanes: {sides:?}"
    );
}

#[test]
fn lower_half_linear_dim_prefers_below_over_crossing_view() {
    let area = Box2 {
        low: P2::new(-187.0, -302.0),
        high: P2::new(187.0, 420.0),
    };
    let frame = Frame {
        camera: Camera::named("left").unwrap(),
        scale: 1.0,
        turn: 0.0,
    };
    let cavity = Size::Span {
        a: V3::new(0.0, -107.0, -283.0),
        b: V3::new(0.0, 107.0, -283.0),
        around: arc_solid::Box3 {
            low: V3::new(-10.0, -107.0, -283.0),
            high: V3::new(10.0, 107.0, 1.0),
        },
        label: "214".to_owned(),
        value: 214.0,
        cut: true,
        base: crate::marks::Base::default(),
    };
    let blocker = Stroke {
        ink: Ink::Outline,
        path: Path2::Line(P2::new(-107.0, -312.0), P2::new(107.0, -312.0)),
    };
    let items = annotate(&frame, (area, 10.0), &[blocker], &[&cavity], &[]);
    let dims: Vec<&Dim> = items
        .iter()
        .filter_map(|item| match item {
            Item::Dim(dim) => Some(dim),
            _ => None,
        })
        .collect();
    assert_eq!(dims.len(), 1, "{dims:?}");
    assert!(
        dims[0].line.y < area.low.y,
        "lower-half cavity dim jumped above view: {:?} vs {area:?}",
        dims[0].line
    );
}

#[test]
fn interior_bearing_fit_stays_local_despite_nearby_strokes() {
    let area = Box2 {
        low: P2::new(-350.0, -300.0),
        high: P2::new(610.0, 360.0),
    };
    let frame = Frame {
        camera: Camera::named("front").unwrap(),
        scale: 1.0,
        turn: 0.0,
    };
    let seat = Size::Round {
        from: V3::new(188.9, 0.0, 200.0),
        to: V3::new(205.9, 0.0, 200.0),
        r: 17.5,
        label: "\u{2300}35 k6".to_owned(),
        value: 35.0,
        hole: false,
        at: None,
        twins: Vec::new(),
        path: "seat".to_owned(),
        own: true,
    };
    let wall_l = Stroke {
        ink: Ink::Outline,
        path: Path2::Line(P2::new(178.0, 170.0), P2::new(178.0, 230.0)),
    };
    let wall_r = Stroke {
        ink: Ink::Outline,
        path: Path2::Line(P2::new(216.0, 170.0), P2::new(216.0, 230.0)),
    };
    let hatch = Item::Hatch(crate::paper::Hatch {
        loops: vec![vec![
            (P2::new(185.0, 180.0), 0.0),
            (P2::new(210.0, 180.0), 0.0),
            (P2::new(210.0, 220.0), 0.0),
            (P2::new(185.0, 220.0), 0.0),
        ]],
        turn: std::f64::consts::FRAC_PI_4,
        gap: 4.0,
        cross: false,
        phase: 0.0,
        origin: P2::default(),
    });
    let items = annotate(&frame, (area, 10.0), &[wall_l, wall_r], &[&seat], &[hatch]);
    let dims: Vec<&Dim> = items
        .iter()
        .filter_map(|item| match item {
            Item::Dim(dim) => Some(dim),
            _ => None,
        })
        .collect();
    assert_eq!(dims.len(), 1, "{dims:?}");
    assert!(
        inside(dims[0], area),
        "interior bearing fit escaped to far edge: {:?} vs {area:?}",
        dims[0].line
    );
    let max_ext = dims[0]
        .lines()
        .iter()
        .skip(1)
        .map(|(a, b)| (a.x - b.x).abs())
        .fold(0.0, f64::max);
    assert!(max_ext <= 50.0, "extension line too long: {max_ext}");
}

#[test]
fn bottom_anchored_span_picks_below_even_when_part_box_spans_view() {
    let area = Box2 {
        low: P2::new(0.0, 0.0),
        high: P2::new(500.0, 400.0),
    };
    let frame = Frame {
        camera: Camera::named("front").unwrap(),
        scale: 1.0,
        turn: 0.0,
    };
    let foot_span = Size::Span {
        a: V3::new(150.0, 0.0, 0.0),
        b: V3::new(350.0, 0.0, 0.0),
        around: arc_solid::Box3 {
            low: V3::new(100.0, -50.0, 0.0),
            high: V3::new(400.0, 50.0, 400.0),
        },
        label: "200".to_owned(),
        value: 200.0,
        cut: false,
        base: crate::marks::Base::default(),
    };
    let items = annotate(&frame, (area, 10.0), &[], &[&foot_span], &[]);
    let dims: Vec<&Dim> = items
        .iter()
        .filter_map(|item| match item {
            Item::Dim(dim) => Some(dim),
            _ => None,
        })
        .collect();
    assert_eq!(dims.len(), 1, "{dims:?}");
    assert!(
        dims[0].line.y < area.low.y,
        "bottom-anchored span shot above view: {:?} vs {area:?}",
        dims[0].line
    );
}

#[test]
fn upper_anchored_horizontal_span_picks_above_even_when_part_box_spans_view() {
    let area = Box2 {
        low: P2::new(0.0, 0.0),
        high: P2::new(600.0, 400.0),
    };
    let ends = (P2::new(150.0, 320.0), P2::new(350.0, 320.0));
    assert_eq!(linear_side(ends, area, area, 6.0), Some(Side::Above));
}

#[test]
fn asymmetric_outer_spans_prefer_near_margin_over_balancing() {
    let area = Box2 {
        low: P2::new(0.0, 0.0),
        high: P2::new(600.0, 450.0),
    };
    let right_ends = (P2::new(390.0, 6.0), P2::new(390.0, 415.0));
    assert_eq!(
        usual_side(right_ends, area, area, (0, 1), (20.0, 6.0)),
        (Side::Beside, Side::Before)
    );
    let left_ends = (P2::new(210.0, 6.0), P2::new(210.0, 415.0));
    assert_eq!(
        usual_side(left_ends, area, area, (1, 0), (20.0, 6.0)),
        (Side::Before, Side::Beside)
    );
    let centered = (P2::new(300.0, 6.0), P2::new(300.0, 415.0));
    assert_eq!(
        usual_side(centered, area, area, (0, 1), (20.0, 6.0)),
        (Side::Before, Side::Beside)
    );
    let top_ends = (P2::new(20.0, 320.0), P2::new(580.0, 320.0));
    assert_eq!(
        usual_side(top_ends, area, area, (0, 0), (20.0, 6.0)),
        (Side::Above, Side::Below)
    );
    let bottom_ends = (P2::new(20.0, 100.0), P2::new(580.0, 100.0));
    assert_eq!(
        usual_side(bottom_ends, area, area, (0, 0), (20.0, 6.0)),
        (Side::Below, Side::Above)
    );
}

#[test]
fn asymmetric_vertical_dims_pick_near_margin() {
    let area = Box2 {
        low: P2::new(0.0, 0.0),
        high: P2::new(600.0, 450.0),
    };
    let frame = Frame {
        camera: Camera::named("front").unwrap(),
        scale: 1.0,
        turn: 0.0,
    };
    let full = arc_solid::Box3 {
        low: V3::new(0.0, -50.0, 0.0),
        high: V3::new(600.0, 50.0, 450.0),
    };
    let right_span = Size::Span {
        a: V3::new(400.0, 0.0, 6.0),
        b: V3::new(400.0, 0.0, 415.0),
        around: full,
        label: "409".to_owned(),
        value: 409.0,
        cut: false,
        base: crate::marks::Base::default(),
    };
    let left_span = Size::Span {
        a: V3::new(150.0, 0.0, 6.0),
        b: V3::new(150.0, 0.0, 415.0),
        around: full,
        label: "409".to_owned(),
        value: 409.0,
        cut: false,
        base: crate::marks::Base::default(),
    };
    let right_items = annotate(&frame, (area, 10.0), &[], &[&right_span], &[]);
    let right_dim = right_items
        .iter()
        .find_map(|item| match item {
            Item::Dim(dim) => Some(dim),
            _ => None,
        })
        .unwrap();
    assert!(
        right_dim.line.x > area.high.x,
        "right-side vertical dim crossed to left margin: {:?}",
        right_dim.line
    );
    let left_items = annotate(&frame, (area, 10.0), &[], &[&left_span], &[]);
    let left_dim = left_items
        .iter()
        .find_map(|item| match item {
            Item::Dim(dim) => Some(dim),
            _ => None,
        })
        .unwrap();
    assert!(
        left_dim.line.x < area.low.x,
        "left-side vertical dim crossed to right margin: {:?}",
        left_dim.line
    );
}

#[test]
fn explicit_left_steer_keeps_right_feature_on_left_margin() {
    let frame = Frame {
        camera: Camera::named("front").unwrap(),
        scale: 1.0,
        turn: 0.0,
    };
    let box_strokes = [
        Stroke {
            ink: Ink::Outline,
            path: Path2::Line(P2::new(0.0, 0.0), P2::new(600.0, 0.0)),
        },
        Stroke {
            ink: Ink::Outline,
            path: Path2::Line(P2::new(600.0, 0.0), P2::new(600.0, 450.0)),
        },
        Stroke {
            ink: Ink::Outline,
            path: Path2::Line(P2::new(600.0, 450.0), P2::new(0.0, 450.0)),
        },
        Stroke {
            ink: Ink::Outline,
            path: Path2::Line(P2::new(0.0, 450.0), P2::new(0.0, 0.0)),
        },
    ];
    let form = crate::marks::form::Form::read(&box_strokes);
    let value = arc_design::Value::Record(vec![(
        "side".to_owned(),
        arc_design::Value::Text("left".to_owned()),
    )]);
    let steer = crate::steer::Steer::read(&value).unwrap();
    assert_eq!(steer.side, Some(crate::steer::Side::Left));
    let asked = crate::marks::ask::Asked {
        picks: vec![crate::marks::pick::Pick::new(
            crate::marks::pick::Shape::Along {
                a: P2::new(400.0, 6.0),
                b: P2::new(400.0, 415.0),
                gaps: (0.0, 0.0),
                upright: true,
                far: steer.side.unwrap().far(),
            },
            409.0,
            crate::marks::ask::Hold {
                asked: true,
                side: steer.side,
                ..crate::marks::ask::Hold::default()
            },
        )],
        hidden: Vec::new(),
    };
    let sketch =
        crate::marks::spread::Sketch::new((form, asked), &|_| false, (false, false), &[]).unwrap();
    let node = arc_design::Node::told("part", "part".to_owned(), Vec::new());
    let mut wrong = Vec::new();
    let placed_items = sketch.spread(
        &frame,
        crate::marks::Style::read(&node, &mut wrong),
        &crate::marks::Written::default(),
        &[],
    );
    let placed = placed_items
        .iter()
        .find_map(|item| match item {
            Item::Dim(dim) => Some(dim),
            _ => None,
        })
        .unwrap();
    assert!(
        placed.line.x < 0.0,
        "explicit side=left steer was overridden: {:?}",
        placed.line
    );
}

#[test]
fn steered_keyway_depth_and_width_dims_obey_declarative_sides() {
    use arc_solid::Box3;

    use crate::marks::Base;
    use crate::steer::Side as SteerSide;

    let frame = Frame {
        camera: Camera::named("left").unwrap(),
        scale: 1.0,
        turn: 0.0,
    };
    let area = Box2 {
        low: P2::new(-100.0, -100.0),
        high: P2::new(100.0, 100.0),
    };
    let depth_span = |side: SteerSide| Size::Span {
        a: V3::new(0.0, 0.0, -60.0),
        b: V3::new(0.0, 0.0, 71.0),
        around: Box3 {
            low: V3::new(0.0, -16.0, -60.0),
            high: V3::new(40.0, 16.0, 71.0),
        },
        label: "131 +0,2/0".to_owned(),
        value: 131.0,
        cut: true,
        base: Base {
            stated: true,
            side: Some(side),
            ..Base::default()
        },
    };
    let width_span = |side: SteerSide| Size::Span {
        a: V3::new(0.0, -16.0, 71.0),
        b: V3::new(0.0, 16.0, 71.0),
        around: Box3 {
            low: V3::new(0.0, -16.0, 60.0),
            high: V3::new(40.0, 16.0, 71.0),
        },
        label: "32 \u{b1}0,021".to_owned(),
        value: 32.0,
        cut: true,
        base: Base {
            stated: true,
            side: Some(side),
            ..Base::default()
        },
    };

    let depth_right = depth_span(SteerSide::Right);
    let items = annotate(&frame, (area, 10.0), &[], &[&depth_right], &[]);
    let Item::Dim(dim) = &items[0] else {
        panic!("expected dim");
    };
    assert!(dim.line.x > area.high.x, "expected right side: {dim:?}");

    let depth_left = depth_span(SteerSide::Left);
    let items = annotate(&frame, (area, 10.0), &[], &[&depth_left], &[]);
    let Item::Dim(dim) = &items[0] else {
        panic!("expected dim");
    };
    assert!(dim.line.x < area.low.x, "expected left side: {dim:?}");

    let width_top = width_span(SteerSide::Above);
    let items = annotate(&frame, (area, 10.0), &[], &[&width_top], &[]);
    let Item::Dim(dim) = &items[0] else {
        panic!("expected dim");
    };
    assert!(dim.line.y > 71.0, "expected above slot: {dim:?}");

    let width_left = width_span(SteerSide::Left);
    let items = annotate(&frame, (area, 10.0), &[], &[&width_left], &[]);
    let Item::Dim(dim) = &items[0] else {
        panic!("expected dim");
    };
    assert!(
        dim.words().at.x < -16.0,
        "expected left-slid width text: {:?} {:?}",
        dim.words().at,
        dim
    );

    let width_right = width_span(SteerSide::Right);
    let items = annotate(&frame, (area, 10.0), &[], &[&width_right], &[]);
    let Item::Dim(dim) = &items[0] else {
        panic!("expected dim");
    };
    assert!(
        dim.words().at.x > 16.0,
        "expected right-slid width text: {:?} {:?}",
        dim.words().at,
        dim
    );
}
