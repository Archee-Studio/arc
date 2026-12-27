use super::super::blend::blend_with;
use super::super::{Made, Piece};
use super::joined;
use crate::camera::Camera;
use crate::flat::{Box2, P2};
use crate::section::Loop;
use crate::sight::Plane;

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<P2> {
    vec![
        P2::new(x0, y0),
        P2::new(x1, y0),
        P2::new(x1, y1),
        P2::new(x0, y1),
    ]
}

fn window(ring: Vec<P2>, deep: f64) -> Piece {
    let camera = Camera::named("front").unwrap();
    let plane = Plane {
        at: camera.toward * deep,
        toward: camera.toward,
    };
    let reach = Box2::around(ring.iter().copied());
    let mut out = Piece::with_corners(
        Some(plane),
        ring.clone(),
        ring.clone(),
        reach,
        camera,
        Vec::new(),
        String::new(),
    );
    let ends = ring.iter().zip(ring.iter().cycle().skip(1));
    out.breaks = ends
        .map(|(a, b)| crate::flat::Path2::Line(*a, *b))
        .collect();
    out
}

fn wall() -> Vec<Loop> {
    let ring = rect(-200.0, -200.0, 200.0, 200.0);
    vec![ring.into_iter().map(|p| (p, 0.0)).collect()]
}

fn hatched(pieces: Vec<Piece>) -> (usize, Vec<f64>) {
    let (_, pieces): (Vec<usize>, Vec<Piece>) = joined(pieces).into_iter().unzip();
    let out = blend_with(&pieces, &|_, _| Made {
        cut: vec![(0, wall())],
        ..Made::default()
    });
    let areas = out.cut.iter().flat_map(|(_, loops)| loops).map(|ring| {
        let points: Vec<P2> = ring.iter().map(|(p, _)| *p).collect();
        super::size(&points)
    });
    (pieces.len(), areas.collect())
}

#[test]
fn windows_that_overlap_on_one_plane_are_cut_and_hatched_once() {
    let (count, areas) = hatched(vec![
        window(rect(0.0, 0.0, 60.0, 40.0), 0.0),
        window(rect(40.0, 20.0, 100.0, 60.0), 0.0),
    ]);
    assert_eq!((count, areas.len()), (1, 1), "{areas:?}");
    assert!((areas[0] - 4400.0).abs() < 1.0, "{areas:?}");
}

#[test]
fn a_window_inside_another_adds_nothing() {
    let (count, areas) = hatched(vec![
        window(rect(0.0, 0.0, 100.0, 40.0), 0.0),
        window(rect(10.0, 10.0, 20.0, 20.0), 0.0),
    ]);
    assert_eq!((count, areas.len()), (1, 1), "{areas:?}");
    assert!((areas[0] - 4000.0).abs() < 1.0, "{areas:?}");
}

#[test]
fn a_joined_window_keeps_no_break_line_inside_it() {
    let out = joined(vec![
        window(rect(0.0, 0.0, 60.0, 40.0), 0.0),
        window(rect(40.0, 20.0, 100.0, 60.0), 0.0),
    ]);
    let long: f64 = out[0]
        .1
        .break_paths()
        .iter()
        .map(crate::flat::Path2::length)
        .sum();
    assert!((long - 320.0).abs() < 1.0, "{long}");
}

#[test]
fn windows_on_two_planes_never_hatch_the_same_spot() {
    let (count, areas) = hatched(vec![
        window(rect(0.0, 0.0, 60.0, 40.0), 0.0),
        window(rect(40.0, 20.0, 80.0, 60.0), 5.0),
    ]);
    assert_eq!(count, 2);
    let sum: f64 = areas.iter().sum();
    assert!((sum - 3600.0).abs() < 1.0, "{areas:?}");
}

#[test]
fn windows_apart_stay_apart() {
    let (count, areas) = hatched(vec![
        window(rect(0.0, 0.0, 20.0, 20.0), 0.0),
        window(rect(40.0, 0.0, 60.0, 20.0), 0.0),
    ]);
    assert_eq!((count, areas.len()), (2, 2), "{areas:?}");
}

fn wavy(low: P2, high: P2, step: f64) -> Vec<P2> {
    let corners = rect(low.x, low.y, high.x, high.y);
    let sides = corners.iter().zip(corners.iter().cycle().skip(1));
    let mut out = Vec::new();
    for (a, b) in sides {
        let long = a.to(*b);
        let mut run = 0.0;
        while run < long {
            let out_by = 1.5 * (run * 0.31).sin();
            out.push(a.mix(*b, run / long).along(a.way(*b).left(), out_by));
            run += step;
        }
    }
    out
}

#[test]
fn windows_with_wavy_edges_join_too() {
    for (step, high) in [(1.3, 61.0), (0.4, 55.7), (3.1, 48.2), (0.7, 60.0)] {
        let (count, areas) = hatched(vec![
            window(wavy(P2::new(0.0, 0.0), P2::new(160.0, 40.0), step), 0.0),
            window(wavy(P2::new(-20.0, -7.0), P2::new(33.0, high), step), 0.0),
        ]);
        assert_eq!((count, areas.len()), (1, 1), "{step} {areas:?}");
    }
}
