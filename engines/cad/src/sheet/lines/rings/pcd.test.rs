use arc_design::Node;
use arc_solid::{Body, Leaf, Outline, Pose, Shape, Vertex};

use super::*;
use crate::camera::Camera;
use crate::flat::Path2;
use crate::sheet::lines::Held;
use crate::sheet::lines::rings::emit;

fn ring_points(center: P2, radius: f64, degs: &[f64]) -> Vec<P2> {
    degs.iter()
        .map(|deg| center.polar(radius, deg.to_radians()))
        .collect()
}

fn cyl(r: f64, width: f64) -> Shape {
    let v = |x: f64, y: f64| Vertex { x, y, bulge: 0.0 };
    Shape::Turn {
        outline: Outline {
            vertices: vec![v(0.0, 0.0), v(width, 0.0), v(width, r), v(0.0, r)],
        },
        sweep: TAU,
    }
}

fn hole_leaf(leaf_path: &str, pose: Pose, r: f64, depth: f64) -> Leaf {
    Leaf::new(leaf_path, cyl(r, depth), pose).hole()
}

fn close_p2(a: P2, b: P2, tol: f64) -> bool {
    a.to(b) < tol
}

#[test]
fn fits_four_bolt_ring_diagonal() {
    let expected = P2::new(12.5, -7.0);
    let pts = ring_points(expected, 45.0, &[-135.0, -45.0, 45.0, 135.0]);
    let (center, r) = fit_circle(&pts).unwrap();
    assert!(close_p2(center, expected, 1e-6));
    assert!((r - 45.0).abs() < 1e-6);
}

#[test]
fn fits_six_bolt_ring() {
    let expected = P2::new(-3.0, 20.0);
    let pts = ring_points(expected, 60.0, &[-150.0, -90.0, -30.0, 30.0, 90.0, 150.0]);
    let (center, r) = fit_circle(&pts).unwrap();
    assert!(close_p2(center, expected, 1e-6));
    assert!((r - 60.0).abs() < 1e-6);
}

#[test]
fn fits_four_hole_ring_cardinal() {
    let expected = P2::new(0.0, 0.0);
    let pts = ring_points(expected, 32.0, &[0.0, 90.0, 180.0, 270.0]);
    let (center, r) = fit_circle(&pts).unwrap();
    assert!(close_p2(center, expected, 1e-6));
    assert!((r - 32.0).abs() < 1e-6);
}

#[test]
fn rejects_collinear_and_clustered_points() {
    let line = vec![
        P2::new(0.0, 0.0),
        P2::new(20.0, 0.0),
        P2::new(40.0, 0.0),
        P2::new(60.0, 0.0),
    ];
    assert!(fit_circle(&line).is_none());

    let clustered = ring_points(P2::new(0.0, 0.0), 50.0, &[0.0, 20.0, 40.0]);
    assert!(fit_circle(&clustered).is_none());

    let rect = vec![
        P2::new(-100.0, -45.0),
        P2::new(100.0, -45.0),
        P2::new(100.0, 45.0),
        P2::new(-100.0, 45.0),
    ];
    assert!(fit_circle(&rect).is_none());

    let near_square_rect = vec![
        P2::new(-60.0, -63.54),
        P2::new(60.0, -63.54),
        P2::new(60.0, 63.54),
        P2::new(-60.0, 63.54),
    ];
    assert!(fit_circle(&near_square_rect).is_none());
}

#[test]
fn detects_hole_ring_pcd_and_crosses() {
    let pcd_r = 40.0;
    let leaves: Vec<Leaf> = [0.0_f64, 90.0, 180.0, 270.0]
        .into_iter()
        .map(|deg| {
            let rad = deg.to_radians();
            let at = V3::new(pcd_r * rad.cos(), 0.0, pcd_r * rad.sin());
            hole_leaf("flange.hole", Pose::new(at, V3::Y, -V3::X), 4.0, 15.0)
        })
        .collect();
    let body = Body {
        path: "flange".to_owned(),
        leaves,
    };
    let root = Node::told("flange", "flange".to_owned(), vec![]);
    let front = Camera::named("front").unwrap();
    let mut out = Vec::new();
    emit(&root, &[body], &front, Held::All, None, &mut out);
    let arcs: Vec<(P2, f64)> = out
        .iter()
        .filter_map(|c| match c {
            Center::Path(Path2::Arc { center, radius, .. }) => Some((*center, *radius)),
            _ => None,
        })
        .collect();
    let crosses = out
        .iter()
        .filter(|c| matches!(c, Center::Radial(..)))
        .count();
    assert_eq!(arcs.len(), 1);
    assert!(close_p2(arcs[0].0, P2::new(0.0, 0.0), 1e-6));
    assert!((arcs[0].1 - pcd_r).abs() < 1e-6);
    assert_eq!(crosses, 4);
}

#[test]
fn detects_six_bolt_valve_cover_across_sibling_subnodes_with_varied_depths() {
    let pcd_r = 55.0;
    let specs = [
        ("valve.bank_a.boss", 0.0_f64, 12.0),
        ("valve.bank_a.boss", 60.0_f64, 24.0),
        ("valve.bank_b.boss", 120.0_f64, 12.0),
        ("valve.bank_b.boss", 180.0_f64, 24.0),
        ("valve.bank_c.boss", 240.0_f64, 12.0),
        ("valve.bank_c.boss", 300.0_f64, 24.0),
    ];
    let mut bodies: Vec<Body> = specs
        .iter()
        .enumerate()
        .map(|(i, (path, deg, depth))| {
            let rad = deg.to_radians();
            let at = V3::new(pcd_r * rad.cos(), 0.0, pcd_r * rad.sin());
            Body {
                path: format!("{path}#{i}"),
                leaves: vec![hole_leaf(
                    &format!("{path}#{i}.bore"),
                    Pose::new(at, V3::Y, -V3::X),
                    4.5,
                    *depth,
                )],
            }
        })
        .collect();
    for (i, (path, deg, depth)) in specs.iter().enumerate() {
        let rad = deg.to_radians();
        let at = V3::new(pcd_r * rad.cos(), 0.0, pcd_r * rad.sin());
        let shank_path = format!("{path}_bolt#{i}");
        bodies.push(Body {
            path: shank_path.clone(),
            leaves: vec![Leaf::new(
                format!("{shank_path}.shank"),
                cyl(4.0, *depth),
                Pose::new(at, V3::Y, -V3::X),
            )],
        });
    }
    let root = Node::told("valve", "valve".to_owned(), vec![]);
    let front = Camera::named("front").unwrap();
    let mut out = Vec::new();
    emit(&root, &bodies, &front, Held::All, None, &mut out);
    let arcs: Vec<(P2, f64)> = out
        .iter()
        .filter_map(|c| match c {
            Center::Path(Path2::Arc { center, radius, .. }) => Some((*center, *radius)),
            _ => None,
        })
        .collect();
    let crosses = out
        .iter()
        .filter(|c| matches!(c, Center::Radial(..)))
        .count();
    assert_eq!(arcs.len(), 1);
    assert!(close_p2(arcs[0].0, P2::new(0.0, 0.0), 1e-6));
    assert!((arcs[0].1 - pcd_r).abs() < 1e-6);
    assert_eq!(crosses, 12);
}

#[test]
fn emits_visible_front_bolt_ring_and_suppresses_occluded_rear_ring() {
    let pcd_r = 45.0;
    let degs = [-135.0_f64, -45.0, 45.0, 135.0];
    let front_leaves: Vec<Leaf> = degs
        .into_iter()
        .map(|deg| {
            let rad = deg.to_radians();
            let at = V3::new(pcd_r * rad.cos(), 40.0, pcd_r * rad.sin());
            hole_leaf("box.front.hole", Pose::new(at, V3::Y, -V3::X), 5.5, 16.0)
        })
        .collect();
    let rear_leaves: Vec<Leaf> = degs
        .into_iter()
        .map(|deg| {
            let rad = deg.to_radians();
            let at = V3::new(150.0 + pcd_r * rad.cos(), -40.0, pcd_r * rad.sin());
            hole_leaf("box.rear.hole", Pose::new(at, V3::Y, -V3::X), 4.5, 16.0)
        })
        .collect();
    let bodies = [
        Body {
            path: "box.front".to_owned(),
            leaves: front_leaves,
        },
        Body {
            path: "box.rear".to_owned(),
            leaves: rear_leaves,
        },
    ];
    let root = Node::told("box", "box".to_owned(), vec![]);
    let front = Camera::named("front").unwrap();
    let strokes: Vec<Stroke> = degs
        .into_iter()
        .map(|deg| {
            let rad = deg.to_radians();
            Stroke {
                ink: Ink::Thin,
                path: Path2::Arc {
                    center: front.flat(V3::new(pcd_r * rad.cos(), 40.0, pcd_r * rad.sin())),
                    radius: 7.76,
                    from: 0.0,
                    sweep: TAU,
                },
            }
        })
        .chain(degs.into_iter().map(|deg| {
            let rad = deg.to_radians();
            Stroke {
                ink: Ink::Hidden,
                path: Path2::Arc {
                    center: front.flat(V3::new(
                        150.0 + pcd_r * rad.cos(),
                        -40.0,
                        pcd_r * rad.sin(),
                    )),
                    radius: 4.5,
                    from: 0.0,
                    sweep: TAU,
                },
            }
        }))
        .collect();
    let mut out = Vec::new();
    emit(&root, &bodies, &front, Held::All, Some(&strokes), &mut out);
    let arcs: Vec<(P2, f64)> = out
        .iter()
        .filter_map(|c| match c {
            Center::Path(Path2::Arc { center, radius, .. }) => Some((*center, *radius)),
            _ => None,
        })
        .collect();
    let crosses = out
        .iter()
        .filter(|c| matches!(c, Center::Radial(..)))
        .count();
    assert_eq!(arcs.len(), 1);
    assert!(close_p2(arcs[0].0, P2::new(0.0, 0.0), 1e-6));
    assert!((arcs[0].1 - pcd_r).abs() < 1e-6);
    assert_eq!(crosses, 4);

    let rect_pts = [
        V3::new(-60.0, -40.0, -63.54),
        V3::new(-60.0, -40.0, 63.54),
        V3::new(60.0, -40.0, 63.54),
        V3::new(60.0, -40.0, -63.54),
    ];
    let mut rect_leaves: Vec<Leaf> = rect_pts
        .into_iter()
        .map(|at| hole_leaf("box.win.hole", Pose::new(at, V3::Y, -V3::X), 4.5, 16.0))
        .collect();
    for at in [V3::new(-60.0, -42.0, -63.47), V3::new(60.0, -42.0, -63.47)] {
        rect_leaves.push(hole_leaf(
            "box.win.pad",
            Pose::new(at, V3::Y, -V3::X),
            4.5,
            5.0,
        ));
    }
    let rect_body = [Body {
        path: "box.win".to_owned(),
        leaves: rect_leaves,
    }];
    let three_visible: Vec<Stroke> = rect_pts
        .into_iter()
        .take(3)
        .map(|at| Stroke {
            ink: Ink::Outline,
            path: Path2::Arc {
                center: front.flat(at),
                radius: 4.5,
                from: 0.0,
                sweep: TAU,
            },
        })
        .collect();
    let mut rect_out = Vec::new();
    emit(
        &root,
        &rect_body,
        &front,
        Held::All,
        Some(&three_visible),
        &mut rect_out,
    );
    assert!(rect_out.is_empty());
}

#[test]
fn unevenly_spaced_holes_on_one_circle_are_no_bolt_circle() {
    let hub = P2::new(40.0, -15.0);
    for degs in [
        &[0.0, 97.0, 211.0][..],
        &[0.0, 75.0, 180.0, 262.0][..],
        &[10.0, 70.0, 145.0, 230.0, 300.0][..],
    ] {
        assert!(
            fit_circle(&ring_points(hub, 541.5, degs)).is_none(),
            "{degs:?}"
        );
    }
    let half = ring_points(hub, 80.0, &[0.0, 60.0, 120.0]);
    assert!(fit_circle(&half).is_some());
}
