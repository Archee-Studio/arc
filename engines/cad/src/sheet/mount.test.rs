use std::collections::HashMap;

use arc_solid::{Body, Box3, Leaf, Outline, Pose, Shape, V3};

use super::envelope;
use super::{CELL, Hole, cell_key, feet, has_nearby_hole, span_tree};
use crate::marks::{Size, Written};

fn box_leaf(name: &str, low: V3, high: V3) -> Leaf {
    let outline = Outline::polygon(&[
        (low.y, low.z),
        (high.y, low.z),
        (high.y, high.z),
        (low.y, high.z),
    ]);
    let shape = Shape::Extrude {
        outline,
        length: high.x - low.x,
    };
    let pose = Pose::new(V3::new(low.x, 0.0, 0.0), V3::X, V3::Y);
    Leaf::new(name, shape, pose)
}

fn hole_leaf(x: f64, y: f64, height: f64, r: f64) -> Leaf {
    let outline = Outline::polygon(&[(0.0, 0.0), (height, 0.0), (height, r), (0.0, r)]);
    let shape = Shape::Turn {
        outline,
        sweep: std::f64::consts::TAU,
    };
    let pose = Pose::new(V3::new(x, y, 0.0), V3::Z, V3::X);
    Leaf::new("base.hole", shape, pose).hole()
}

#[derive(Clone, Copy)]
enum Axis {
    X,
    Y,
}

fn spans_along(sizes: &[Size], axis: Axis) -> Vec<f64> {
    let mut values: Vec<f64> = sizes
        .iter()
        .filter_map(|s| match s {
            Size::Span { a, b, value, .. } => {
                let is_x = (b.x - a.x).abs() > (b.y - a.y).abs();
                let wanted_x = matches!(axis, Axis::X);
                (is_x == wanted_x).then_some(*value)
            }
            _ => None,
        })
        .collect();
    values.sort_by(f64::total_cmp);
    values
}

#[test]
fn apart_emits_non_redundant_mst_for_parallel_and_crossing_axles() {
    let reach = Box3 {
        low: V3::new(0.0, 0.0, 0.0),
        high: V3::new(744.0, 300.0, 300.0),
    };
    let written = Written::default();
    let parallel = [
        (V3::new(0.0, 0.0, 100.0), V3::Y),
        (V3::new(250.0, 0.0, 100.0), V3::Y),
        (V3::new(565.0, 0.0, 100.0), V3::Y),
    ];
    let mut out = Vec::new();
    span_tree(&parallel, reach, &written, &mut out);
    let mut values: Vec<f64> = out
        .iter()
        .filter_map(|s| match s {
            Size::Span { value, .. } => Some(*value),
            _ => None,
        })
        .collect();
    values.sort_by(f64::total_cmp);
    assert_eq!(values, [250.0, 315.0]);

    let mixed = [
        (V3::new(0.0, 0.0, 100.0), V3::Y),
        (V3::new(250.0, 0.0, 100.0), V3::Y),
        (V3::new(250.0, 100.0, 160.0), V3::X),
    ];
    let mut out = Vec::new();
    span_tree(&mixed, reach, &written, &mut out);
    let mut values: Vec<f64> = out
        .iter()
        .filter_map(|s| match s {
            Size::Span { value, .. } => Some(*value),
            _ => None,
        })
        .collect();
    values.sort_by(f64::total_cmp);
    assert_eq!(values, [60.0, 250.0]);
}

#[test]
fn feet_emits_pitch_chain_edge_offsets_and_total_spans() {
    let reach = Box3 {
        low: V3::new(0.0, 0.0, 0.0),
        high: V3::new(744.0, 400.0, 200.0),
    };
    let written = Written::default();
    let mut leaves = Vec::new();
    for y in [47.0, 353.0] {
        for x in [72.0, 372.0, 672.0] {
            leaves.push(hole_leaf(x, y, 20.0, 11.0));
        }
    }
    let body = Body {
        path: "base".to_owned(),
        leaves,
    };
    let mut out = Vec::new();
    feet(&[body], &[], reach, &written, &mut out);
    assert_eq!(
        spans_along(&out, Axis::X),
        [72.0, 72.0, 300.0, 300.0, 600.0]
    );
    assert_eq!(spans_along(&out, Axis::Y), [306.0]);
}

#[test]
fn feet_deduplicates_holes_across_cell_boundaries() {
    let mut holes = Vec::new();
    let mut grid: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for pt in [V3::new(0.9997, 0.0, 0.0), V3::new(-0.0004, 0.0, 0.0)] {
        let key = cell_key(pt.x, pt.y, CELL);
        assert!(!has_nearby_hole(&holes, &grid, pt, key));
        let idx = holes.len();
        holes.push(Hole { at: pt, host: None });
        if let Some(cell) = key {
            grid.entry(cell).or_default().push(idx);
        }
    }
    for dup in [
        V3::new(1.0003, 0.0, 0.0),
        V3::new(0.0004, 0.0, 0.0),
        V3::new(0.9997, -0.0005, 0.0),
    ] {
        let key = cell_key(dup.x, dup.y, CELL);
        assert!(has_nearby_hole(&holes, &grid, dup, key));
    }
    let far = V3::new(0.9997, 0.002, 0.0);
    assert!(!has_nearby_hole(
        &holes,
        &grid,
        far,
        cell_key(far.x, far.y, CELL)
    ));

    let reach = Box3 {
        low: V3::new(-50.0, -50.0, 0.0),
        high: V3::new(200.0, 100.0, 50.0),
    };
    let written = Written::default();
    let body = Body {
        path: "base".to_owned(),
        leaves: vec![
            hole_leaf(-0.0004, 0.0, 20.0, 6.0),
            hole_leaf(0.0004, 0.0, 20.0, 6.0),
            hole_leaf(49.9997, 0.0, 20.0, 6.0),
            hole_leaf(50.0003, 0.0, 20.0, 6.0),
            hole_leaf(100.0, 0.0, 20.0, 6.0),
        ],
    };
    let mut out = Vec::new();
    feet(&[body], &[], reach, &written, &mut out);
    let x_spans = spans_along(&out, Axis::X);
    assert_eq!(x_spans.len(), 5);
    assert!((x_spans[0] - 49.9996).abs() < 1e-3);
    assert!((x_spans[1] - 50.0001).abs() < 1e-3);
    assert!((x_spans[2] - 50.0003).abs() < 1e-3);
    assert!((x_spans[3] - 100.0).abs() < 1e-3);
    assert!((x_spans[4] - 100.0004).abs() < 1e-3);
}

#[test]
fn feet_anchor_edge_offsets_and_base_extents_to_mounting_base() {
    let reach = Box3 {
        low: V3::new(-50.0, -35.0, 0.0),
        high: V3::new(794.0, 435.0, 220.0),
    };
    let written = Written::default();
    let mut leaves = vec![
        box_leaf(
            "base.foot",
            V3::new(0.0, 0.0, 0.0),
            V3::new(744.0, 374.0, 20.0),
        ),
        box_leaf(
            "base.deck",
            V3::new(-35.0, -35.0, 200.0),
            V3::new(779.0, 435.0, 220.0),
        ),
    ];
    for y in [34.0, 340.0] {
        for x in [72.0, 372.0, 672.0] {
            leaves.push(hole_leaf(x, y, 20.0, 11.0));
        }
    }
    let base = Body {
        path: "base".to_owned(),
        leaves,
    };
    let overhang = Body {
        path: "overhang".to_owned(),
        leaves: vec![box_leaf(
            "overhang.bar",
            V3::new(-50.0, 150.0, 80.0),
            V3::new(794.0, 250.0, 140.0),
        )],
    };
    let mut out = Vec::new();
    feet(&[base, overhang], &[], reach, &written, &mut out);
    assert_eq!(
        spans_along(&out, Axis::X),
        [72.0, 72.0, 300.0, 300.0, 600.0, 744.0]
    );
    assert_eq!(spans_along(&out, Axis::Y), [306.0, 374.0]);
}

#[test]
fn feet_emit_asymmetric_edge_high_offset_and_skip_matching_reach_extent() {
    let reach = Box3 {
        low: V3::new(0.0, -25.0, 0.0),
        high: V3::new(744.0, 405.0, 200.0),
    };
    let written = Written::default();
    let mut leaves = vec![box_leaf(
        "base.foot",
        V3::new(0.0, 0.0, 0.0),
        V3::new(744.0, 374.0, 20.0),
    )];
    for y in [34.0, 340.0] {
        for x in [60.0, 360.0, 672.0] {
            leaves.push(hole_leaf(x, y, 20.0, 11.0));
        }
    }
    let base = Body {
        path: "base".to_owned(),
        leaves,
    };
    let mut out = Vec::new();
    feet(&[base], &[], reach, &written, &mut out);
    assert_eq!(
        spans_along(&out, Axis::X),
        [60.0, 72.0, 300.0, 312.0, 612.0]
    );
    assert_eq!(spans_along(&out, Axis::Y), [306.0, 374.0]);
}

fn span_labels(sizes: &[Size]) -> Vec<String> {
    let mut out: Vec<String> = sizes
        .iter()
        .filter_map(|s| match s {
            Size::Span { label, .. } => Some(label.clone()),
            _ => None,
        })
        .collect();
    out.sort();
    out
}

fn cut_box_y(name: &str, low: V3, high: V3) -> Leaf {
    let outline = Outline::polygon(&[
        (low.x, low.z),
        (high.x, low.z),
        (high.x, high.z),
        (low.x, high.z),
    ]);
    let shape = Shape::Extrude {
        outline,
        length: high.y - low.y,
    };
    let pose = Pose::new(V3::new(0.0, low.y, 0.0), V3::Y, V3::X);
    Leaf::new(name, shape, pose).hole()
}

#[test]
fn envelope_separates_fixed_body_span_from_protruding_axle_group() {
    let frame = Body {
        path: "case".to_owned(),
        leaves: vec![box_leaf(
            "case.body",
            V3::new(-100.0, -80.0, 0.0),
            V3::new(320.0, 80.0, 200.0),
        )],
    };
    let rotor = Body {
        path: "rotor".to_owned(),
        leaves: vec![box_leaf(
            "rotor.bar",
            V3::new(-165.0, -15.0, 90.0),
            V3::new(260.0, 15.0, 110.0),
        )],
    };
    let clip = Body {
        path: "clip".to_owned(),
        leaves: vec![box_leaf(
            "clip.tab",
            V3::new(-162.0, -4.0, 108.0),
            V3::new(-112.0, 4.0, 114.0),
        )],
    };
    let reach = Box3 {
        low: V3::new(-165.0, -80.0, 0.0),
        high: V3::new(320.0, 80.0, 200.0),
    };
    let groups: [&[usize]; 1] = [&[1]];
    let owners = [1];
    let written = Written::default();
    let mut out = Vec::new();
    envelope::sizes(
        &[frame, rotor, clip],
        &groups,
        &owners,
        reach,
        &written,
        &mut out,
    );
    assert_eq!(span_labels(&out), ["420"]);
}

#[test]
fn envelope_splits_local_top_tab_but_ignores_full_width_step_and_tiny_bump() {
    let main_and_tab = Body {
        path: "case".to_owned(),
        leaves: vec![
            box_leaf(
                "case.main",
                V3::new(0.0, 0.0, 0.0),
                V3::new(400.0, 200.0, 300.0),
            ),
            box_leaf(
                "case.rim",
                V3::new(-30.0, 10.0, 140.0),
                V3::new(430.0, 190.0, 155.0),
            ),
            box_leaf(
                "case.tab",
                V3::new(60.0, 90.0, 300.0),
                V3::new(100.0, 110.0, 345.0),
            ),
        ],
    };
    let reach = main_and_tab.bounds().unwrap();
    let written = Written::default();
    let mut out = Vec::new();
    envelope::sizes(&[main_and_tab], &[], &[], reach, &written, &mut out);
    assert_eq!(span_labels(&out), ["300", "45"]);

    let tiny_bump = Body {
        path: "case".to_owned(),
        leaves: vec![
            box_leaf(
                "case.main",
                V3::new(0.0, 0.0, 0.0),
                V3::new(400.0, 200.0, 300.0),
            ),
            box_leaf(
                "case.bump",
                V3::new(60.0, 90.0, 300.0),
                V3::new(72.0, 110.0, 305.0),
            ),
        ],
    };
    let reach = tiny_bump.bounds().unwrap();
    let mut out = Vec::new();
    envelope::sizes(&[tiny_bump], &[], &[], reach, &written, &mut out);
    assert!(out.is_empty(), "{out:?}");

    let long_stem = Body {
        path: "post".to_owned(),
        leaves: vec![
            box_leaf(
                "post.disc",
                V3::new(0.0, -50.0, -50.0),
                V3::new(10.0, 50.0, 50.0),
            ),
            box_leaf(
                "post.stem",
                V3::new(10.0, -10.0, -10.0),
                V3::new(70.0, 10.0, 10.0),
            ),
        ],
    };
    let reach = long_stem.bounds().unwrap();
    let mut out = Vec::new();
    envelope::sizes(&[long_stem], &[], &[], reach, &written, &mut out);
    assert!(out.is_empty(), "{out:?}");
}

#[test]
fn envelope_emits_bounded_internal_cavity_and_skips_through_or_small_cuts() {
    let hollow = Body {
        path: "case".to_owned(),
        leaves: vec![
            box_leaf(
                "case.wall",
                V3::new(0.0, -100.0, 0.0),
                V3::new(300.0, 100.0, 200.0),
            ),
            cut_box_y(
                "case.room",
                V3::new(12.0, -88.0, 12.0),
                V3::new(288.0, 88.0, 188.0),
            ),
            cut_box_y(
                "case.window",
                V3::new(120.0, -90.0, 80.0),
                V3::new(150.0, -70.0, 110.0),
            ),
        ],
    };
    let reach = hollow.bounds().unwrap();
    let written = Written::default();
    let mut out = Vec::new();
    envelope::sizes(&[hollow], &[], &[], reach, &written, &mut out);
    assert_eq!(span_labels(&out), ["176"]);
    assert!(matches!(&out[0], Size::Span { cut: true, .. }));

    let through_cut = Body {
        path: "case".to_owned(),
        leaves: vec![
            box_leaf(
                "case.wall",
                V3::new(0.0, -100.0, 0.0),
                V3::new(300.0, 100.0, 200.0),
            ),
            cut_box_y(
                "case.slot",
                V3::new(12.0, -100.0, 12.0),
                V3::new(288.0, 100.0, 188.0),
            ),
        ],
    };
    let reach = through_cut.bounds().unwrap();
    let mut out = Vec::new();
    envelope::sizes(&[through_cut], &[], &[], reach, &written, &mut out);
    assert!(out.is_empty(), "{out:?}");
}

#[test]
fn envelope_emits_nothing_for_plain_stacked_blocks_or_all_rotating_bodies() {
    let stacked = vec![
        Body {
            path: "low".to_owned(),
            leaves: vec![box_leaf(
                "low.b",
                V3::new(0.0, 0.0, 0.0),
                V3::new(40.0, 40.0, 20.0),
            )],
        },
        Body {
            path: "high".to_owned(),
            leaves: vec![box_leaf(
                "high.b",
                V3::new(10.0, 10.0, 20.0),
                V3::new(30.0, 30.0, 40.0),
            )],
        },
    ];
    let reach = stacked[0]
        .bounds()
        .unwrap()
        .joined(&stacked[1].bounds().unwrap());
    let written = Written::default();
    let mut out = Vec::new();
    envelope::sizes(&stacked, &[], &[], reach, &written, &mut out);
    assert!(out.is_empty(), "{out:?}");

    let groups: [&[usize]; 1] = [&[0, 1]];
    let owners = [0];
    let mut out = Vec::new();
    envelope::sizes(&stacked, &groups, &owners, reach, &written, &mut out);
    assert!(out.is_empty(), "{out:?}");
}

#[test]
fn envelope_preserves_fractional_labels_and_anchors_fixed_span_on_extreme_leaf() {
    let body = Body {
        path: "case".to_owned(),
        leaves: vec![
            box_leaf(
                "case.base",
                V3::new(0.0, -50.0, 0.0),
                V3::new(200.0, 50.0, 408.9727),
            ),
            box_leaf(
                "case.lug",
                V3::new(-30.0, -10.0, 180.0),
                V3::new(0.0, 10.0, 220.0),
            ),
        ],
    };
    let rotor = Body {
        path: "rotor".to_owned(),
        leaves: vec![box_leaf(
            "rotor.bar",
            V3::new(-60.0, -10.0, 190.0),
            V3::new(230.0, 10.0, 210.0),
        )],
    };
    let reach = body.bounds().unwrap().joined(&rotor.bounds().unwrap());
    let groups: [&[usize]; 1] = [&[1]];
    let owners = [1];
    let written = Written::default();
    let mut out = Vec::new();
    envelope::sizes(&[body, rotor], &groups, &owners, reach, &written, &mut out);
    let x_span = out
        .iter()
        .find_map(|s| match s {
            Size::Span { a, b, label, .. } if (b.x - a.x).abs() > 100.0 => {
                Some((*a, *b, label.clone()))
            }
            _ => None,
        })
        .unwrap();
    assert_eq!(x_span.2, "230");
    assert!((x_span.0.z - 204.48635).abs() < 1e-6, "{x_span:?}");
    assert!((x_span.1.z - 204.48635).abs() < 1e-6, "{x_span:?}");
    let z_body = Body {
        path: "tall".to_owned(),
        leaves: vec![box_leaf(
            "tall.box",
            V3::new(0.0, 0.0, 0.0),
            V3::new(100.0, 100.0, 408.9727),
        )],
    };
    let z_rotor = Body {
        path: "shaft".to_owned(),
        leaves: vec![box_leaf(
            "shaft.bar",
            V3::new(40.0, 40.0, 0.0),
            V3::new(60.0, 60.0, 450.0),
        )],
    };
    let z_reach = z_body.bounds().unwrap().joined(&z_rotor.bounds().unwrap());
    let mut z_out = Vec::new();
    envelope::sizes(
        &[z_body, z_rotor],
        &groups,
        &owners,
        z_reach,
        &written,
        &mut z_out,
    );
    assert!(
        z_out
            .iter()
            .any(|s| matches!(s, Size::Span { label, .. } if label == "408.97")),
        "{z_out:?}"
    );
}

#[test]
fn feet_generalizes_to_y_bottom_and_ignores_single_side_bore() {
    let reach = Box3 {
        low: V3::new(0.0, 0.0, 0.0),
        high: V3::new(200.0, 120.0, 160.0),
    };
    let written = Written::default();
    let hole_y = |x: f64, z: f64| {
        let outline = Outline::polygon(&[(0.0, 0.0), (20.0, 0.0), (20.0, 8.0), (0.0, 8.0)]);
        let shape = Shape::Turn {
            outline,
            sweep: std::f64::consts::TAU,
        };
        let pose = Pose::new(V3::new(x, 0.0, z), V3::Y, V3::X);
        Leaf::new("base.hole", shape, pose).hole()
    };
    let y_up = Body {
        path: "base".to_owned(),
        leaves: vec![
            hole_y(20.0, 30.0),
            hole_y(180.0, 30.0),
            hole_y(20.0, 130.0),
            hole_y(180.0, 130.0),
        ],
    };
    let mut out = Vec::new();
    feet(&[y_up], &[], reach, &written, &mut out);
    assert!(
        out.iter()
            .any(|s| matches!(s, Size::Span { value, .. } if (*value - 160.0).abs() < 1e-6))
    );
    assert!(
        out.iter()
            .any(|s| matches!(s, Size::Span { value, .. } if (*value - 100.0).abs() < 1e-6))
    );

    let side_bore = Body {
        path: "case".to_owned(),
        leaves: vec![
            Leaf::new(
                "case.bore",
                Shape::Turn {
                    outline: Outline::polygon(&[
                        (0.0, 0.0),
                        (20.0, 0.0),
                        (20.0, 15.0),
                        (0.0, 15.0),
                    ]),
                    sweep: std::f64::consts::TAU,
                },
                Pose::new(V3::new(0.0, 60.0, 80.0), V3::X, V3::Y),
            )
            .hole(),
        ],
    };
    let mut out = Vec::new();
    feet(&[side_bore], &[], reach, &written, &mut out);
    assert!(out.is_empty(), "{out:?}");
}
