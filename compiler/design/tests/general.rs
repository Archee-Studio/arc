#![cfg(test)]

use std::f64::consts::{FRAC_PI_4, PI, TAU};

use arc_design::{Design, Library, design};
use arc_solid::{Body, Outline, Pose, Shape, V3};
use arc_syntax::Report;

fn load(text: &str) -> Result<(Design, Vec<Body>), Vec<Report>> {
    let source = text.to_owned();
    let reader = |path: &str| (path == "p.arcl").then(|| source.clone());
    let library = Library::load("p.arcl", &reader)?;
    design(&library, None)
}

fn built(text: &str) -> (Design, Vec<Body>) {
    load(text).unwrap_or_else(|reports| panic!("{reports:?}"))
}

fn signed_area(outline: &Outline) -> f64 {
    outline
        .chords(0.05)
        .iter()
        .map(|(a, b)| a.0.mul_add(b.1, -(a.1 * b.0)))
        .sum::<f64>()
        / 2.0
}

fn assert_orthonormal_rh(pose: &Pose) {
    assert!((pose.x.size() - 1.0).abs() < 1e-9);
    assert!((pose.y.size() - 1.0).abs() < 1e-9);
    assert!((pose.z.size() - 1.0).abs() < 1e-9);
    assert!(pose.x.dot(pose.y).abs() < 1e-9);
    assert!(pose.y.dot(pose.z).abs() < 1e-9);
    assert!(pose.z.dot(pose.x).abs() < 1e-9);
    assert!((pose.x.cross(pose.y) - pose.z).size() < 1e-9);
    assert!((pose.x.cross(pose.y).dot(pose.z) - 1.0).abs() < 1e-9);
}

fn extrude_outline(bodies: &[Body]) -> &Outline {
    assert_eq!(bodies.len(), 1);
    assert_eq!(bodies[0].leaves.len(), 1);
    match &bodies[0].leaves[0].shape {
        Shape::Extrude { outline, .. } => outline,
        other => panic!("expected extrude, got {other:?}"),
    }
}

fn turn_shape(bodies: &[Body]) -> &Shape {
    assert_eq!(bodies.len(), 1);
    assert_eq!(bodies[0].leaves.len(), 1);
    match &bodies[0].leaves[0].shape {
        shape @ Shape::Turn { .. } => shape,
        other => panic!("expected revolve, got {other:?}"),
    }
}

fn arcs(outline: &Outline) -> Vec<((f64, f64), f64)> {
    outline
        .edges()
        .filter_map(|edge| edge.round().map(|round| (round.center, round.radius)))
        .collect()
}

fn assert_same_geometry(cw: &Outline, ccw: &Outline) {
    assert!(signed_area(cw) > 0.0);
    assert!(signed_area(ccw) > 0.0);
    let (cw_low, cw_high) = cw.bounds();
    let (ccw_low, ccw_high) = ccw.bounds();
    assert!((cw_low.0 - ccw_low.0).abs() < 1e-9);
    assert!((cw_low.1 - ccw_low.1).abs() < 1e-9);
    assert!((cw_high.0 - ccw_high.0).abs() < 1e-9);
    assert!((cw_high.1 - ccw_high.1).abs() < 1e-9);
    let cw_arcs = arcs(cw);
    let ccw_arcs = arcs(ccw);
    assert_eq!(cw_arcs.len(), ccw_arcs.len());
    for (center, radius) in &ccw_arcs {
        let matched = cw_arcs.iter().any(|(other_c, other_r)| {
            (other_c.0 - center.0).hypot(other_c.1 - center.1) < 1e-9
                && (other_r - radius).abs() < 1e-9
        });
        assert!(matched, "missing arc {center:?} r={radius}");
    }
    for ix in -2..=32 {
        for iy in -2..=22 {
            let x = f64::from(ix) + 0.37;
            let y = f64::from(iy) + 0.41;
            assert_eq!(
                cw.contains(x, y),
                ccw.contains(x, y),
                "mismatch at ({x}, {y})"
            );
        }
    }
}

#[test]
fn join_zero_tilt_and_yaw_matches_omitted() {
    let base = "arc 0.1.0\n\npart rig {\n  host = block { length = 60 mm, width = 40 mm, height = 30 mm }\n  peg = cylinder { d = 10 mm, length = 20 mm }\n  join peg on host.top { at = 10 mm, across = 5 mm, angle = 25 deg }\n}\n";
    let explicit = "arc 0.1.0\n\npart rig {\n  host = block { length = 60 mm, width = 40 mm, height = 30 mm }\n  peg = cylinder { d = 10 mm, length = 20 mm }\n  join peg on host.top { at = 10 mm, across = 5 mm, angle = 25 deg, tilt = 0 deg, yaw = 0 deg }\n}\n";
    let (a, _) = built(base);
    let (b, _) = built(explicit);
    let pa = a.root.find("peg").unwrap().poses[0];
    let pb = b.root.find("peg").unwrap().poses[0];
    assert_eq!(pa, pb);

    let stand_base = "arc 0.1.0\n\npart rig {\n  host = block { length = 60 mm, width = 40 mm, height = 30 mm }\n  peg = cylinder { d = 10 mm, length = 20 mm }\n  join peg on host.top { centred = true, angle = 15 deg }\n}\n";
    let stand_zero = "arc 0.1.0\n\npart rig {\n  host = block { length = 60 mm, width = 40 mm, height = 30 mm }\n  peg = cylinder { d = 10 mm, length = 20 mm }\n  join peg on host.top { centred = true, angle = 15 deg, tilt = 0 deg, yaw = 0 deg }\n}\n";
    let (sa, _) = built(stand_base);
    let (sb, _) = built(stand_zero);
    assert_eq!(
        sa.root.find("peg").unwrap().poses[0],
        sb.root.find("peg").unwrap().poses[0]
    );
}

#[test]
fn join_nonzero_tilt_and_yaw_orthonormal_and_sloped_cut() {
    let text = "arc 0.1.0\n\npart sloped {\n  host = block { length = 80 mm, width = 80 mm, height = 60 mm }\n  bore = cylinder { d = 8 mm, length = 100 mm, cut = true }\n  join bore on host.top { at = 40 mm, across = 0 mm, lift = -30 mm, tilt = 25 deg, yaw = 35 deg }\n}\n";
    let (design, bodies) = built(text);
    let pose = design.root.find("bore").unwrap().poses[0];
    assert_orthonormal_rh(&pose);
    assert!((pose.x - V3::Z).size() > 0.1);
    let body = &bodies[0];
    let along_axis = pose.at + pose.x * 20.0;
    let beside_axis = along_axis + pose.y * 10.0;
    assert!(!body.contains(along_axis));
    assert!(body.contains(beside_axis));

    let stand = "arc 0.1.0\n\npart sloped {\n  host = block { length = 80 mm, width = 80 mm, height = 60 mm }\n  bore = cylinder { d = 8 mm, length = 100 mm, cut = true }\n  join bore in host.top { centred = true, tilt = 25 deg, yaw = 35 deg }\n}\n";
    let (stand_design, _) = built(stand);
    let stand_pose = stand_design.root.find("bore").unwrap().poses[0];
    assert_orthonormal_rh(&stand_pose);
    assert!((stand_pose.x + V3::Z).size() > 0.1);
}

#[test]
fn revolve_partial_and_full_sweep() {
    let half_text = "arc 0.1.0\n\npart half {\n  body = revolve { outline = [[0 mm, 10 mm], [20 mm, 10 mm], [20 mm, 20 mm], [0 mm, 20 mm]], sweep = 180 deg }\n}\n";
    let full_text = "arc 0.1.0\n\npart full {\n  body = revolve { outline = [[0 mm, 10 mm], [20 mm, 10 mm], [20 mm, 20 mm], [0 mm, 20 mm]], sweep = 360 deg }\n}\n";
    let default_text = "arc 0.1.0\n\npart full {\n  body = revolve { outline = [[0 mm, 10 mm], [20 mm, 10 mm], [20 mm, 20 mm], [0 mm, 20 mm]] }\n}\n";
    let (_, half_bodies) = built(half_text);
    let (_, full_bodies) = built(full_text);
    let (_, default_bodies) = built(default_text);
    let half = turn_shape(&half_bodies);
    let full = turn_shape(&full_bodies);
    let default_shape = turn_shape(&default_bodies);
    assert_eq!(full, default_shape);
    if let Shape::Turn { sweep, .. } = default_shape {
        assert!((*sweep - TAU).abs() < 1e-12);
    }

    let r = 15.0_f64;
    for angle in [0.01, FRAC_PI_4, PI / 2.0, 3.0 * FRAC_PI_4] {
        let p = V3::new(10.0, r * angle.cos(), r * angle.sin());
        assert!(half.contains(p), "expected inside at angle {angle}");
    }
    for angle in [5.0 * FRAC_PI_4, 1.5 * PI, 7.0 * FRAC_PI_4] {
        let p = V3::new(10.0, r * angle.cos(), r * angle.sin());
        assert!(!half.contains(p), "expected outside at angle {angle}");
    }

    for bad in ["0 deg", "-30 deg", "370 deg"] {
        let text = format!(
            "arc 0.1.0\n\npart bad {{\n  body = revolve {{ outline = [[0 mm, 10 mm], [20 mm, 10 mm], [20 mm, 20 mm], [0 mm, 20 mm]], sweep = {bad} }}\n}}\n"
        );
        assert!(load(&text).is_err(), "expected error for sweep = {bad}");
    }
}

#[test]
fn clockwise_outlines_normalize_to_ccw() {
    let plain_cw = "arc 0.1.0\n\npart p {\n  body = extrude { length = 10 mm, outline = [[0 mm, 0 mm], [0 mm, 20 mm], [30 mm, 20 mm], [30 mm, 0 mm]] }\n}\n";
    let plain_ccw = "arc 0.1.0\n\npart p {\n  body = extrude { length = 10 mm, outline = [[0 mm, 0 mm], [30 mm, 0 mm], [30 mm, 20 mm], [0 mm, 20 mm]] }\n}\n";
    assert_same_geometry(
        extrude_outline(&built(plain_cw).1),
        extrude_outline(&built(plain_ccw).1),
    );

    let round_cw = "arc 0.1.0\n\npart p {\n  body = extrude { length = 10 mm, outline = [[0 mm, 0 mm, 4 mm], [0 mm, 20 mm, 3 mm], [30 mm, 20 mm, 2 mm], [30 mm, 0 mm, 5 mm]] }\n}\n";
    let round_ccw = "arc 0.1.0\n\npart p {\n  body = extrude { length = 10 mm, outline = [[0 mm, 0 mm, 4 mm], [30 mm, 0 mm, 5 mm], [30 mm, 20 mm, 2 mm], [0 mm, 20 mm, 3 mm]] }\n}\n";
    assert_same_geometry(
        extrude_outline(&built(round_cw).1),
        extrude_outline(&built(round_ccw).1),
    );

    let trail_cw = "arc 0.1.0\n\npart p {\n  body = extrude { length = 10 mm, outline = [\n    { from = [0 mm, 0 mm], to = [0 mm, 20 mm], fillet = 3 mm },\n    { from = [0 mm, 20 mm], to = [30 mm, 20 mm], fillet = 3 mm },\n    { from = [30 mm, 20 mm], to = [30 mm, 0 mm], fillet = 3 mm },\n    { from = [30 mm, 0 mm], to = [0 mm, 0 mm], fillet = 3 mm }\n  ] }\n}\n";
    let trail_ccw = "arc 0.1.0\n\npart p {\n  body = extrude { length = 10 mm, outline = [\n    { from = [0 mm, 0 mm], to = [30 mm, 0 mm], round = 3 mm },\n    { from = [30 mm, 0 mm], to = [30 mm, 20 mm], round = 3 mm },\n    { from = [30 mm, 20 mm], to = [0 mm, 20 mm], round = 3 mm },\n    { from = [0 mm, 20 mm], to = [0 mm, 0 mm], round = 3 mm }\n  ] }\n}\n";
    assert_same_geometry(
        extrude_outline(&built(trail_cw).1),
        extrude_outline(&built(trail_ccw).1),
    );
}

#[test]
fn design_part_isolates_subtree_and_checks() {
    let text = "arc 0.1.0\n\npart sub {\n  a = block { length = 20 mm, width = 10 mm, height = 10 mm }\n  check 20 mm > 10 mm, \"sub\"\n}\n\npart whole {\n  first = sub {}\n  second = block { length = 40 mm, width = 20 mm, height = 20 mm }\n  join first on second.top { centred = true }\n  check 40 mm > 20 mm, \"whole\"\n}\n";
    let (design, _) = built(text);
    let part = design.part("first").unwrap();
    assert_eq!(part.root.path, "whole.first");
    assert_eq!(part.root.poses, vec![Pose::default()]);
    assert!(part.root.host.is_none());
    assert_eq!(part.checks.len(), 1);
    assert_eq!(part.checks[0].path, "whole.first");
}
