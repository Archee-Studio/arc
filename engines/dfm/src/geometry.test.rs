use std::f64::consts::TAU;

use super::zbvh::hidden_faces_edges;
use super::{
    ArcPart, EPS, Feature, FeatureOp, Point, Section, Segment, Side, closest_pair_mid, segments,
    thinnest_wall,
};

fn inside_oracle(profile: &[Point], point: Point) -> bool {
    let mut inside = false;
    let Some(mut previous) = profile.last().copied() else {
        return inside;
    };
    for &current in profile {
        let (a, b) = (current, previous);
        if (a[1] > point[1]) != (b[1] > point[1]) {
            let x = (b[0] - a[0]) * (point[1] - a[1]) / (b[1] - a[1]) + a[0];
            if point[0] < x {
                inside = !inside;
            }
        }
        previous = current;
    }
    inside
}

fn thinnest_wall_oracle(profile: &[Point]) -> Option<(f64, usize, usize)> {
    let edges = segments(profile);
    let n = edges.len();
    if n < 4 {
        return None;
    }
    let mut best: Option<(f64, usize, usize)> = None;
    for (i, first) in edges.iter().enumerate() {
        for (j, second) in edges.iter().enumerate().skip(i + 1) {
            let adjacent = j == i + 1 || (i == 0 && j == n - 1);
            if adjacent {
                continue;
            }
            let (d, mid) = closest_pair_mid(*first, *second);
            if d > EPS && !inside_oracle(profile, mid) {
                continue;
            }
            if best.is_none_or(|(b, ..)| d < b) {
                best = Some((d, i, j));
            }
        }
    }
    best
}

fn radius_at_oracle(edges: &[Segment], z: f64) -> Option<f64> {
    let mut best: Option<f64> = None;
    for edge in edges {
        let (low, high) = (edge.a[0].min(edge.b[0]), edge.a[0].max(edge.b[0]));
        if z < low - EPS || z > high + EPS {
            continue;
        }
        let span = edge.b[0] - edge.a[0];
        let r = if span.abs() <= EPS {
            edge.a[1].max(edge.b[1])
        } else {
            let t = (z - edge.a[0]) / span;
            (edge.a[1] + t * (edge.b[1] - edge.a[1])).max(edge.a[1].min(edge.b[1]))
        };
        best = Some(best.map_or(r, |b: f64| b.max(r)));
    }
    best
}

fn max_radius_beyond_oracle(edges: &[Segment], z: f64, side: Side) -> Option<f64> {
    let mut best: Option<f64> = None;
    for edge in edges {
        let (low, high) = (edge.a[0].min(edge.b[0]), edge.a[0].max(edge.b[0]));
        let overlaps = match side {
            Side::Above => high > z + EPS,
            Side::Below => low < z - EPS,
        };
        if !overlaps {
            continue;
        }
        let clipped = radius_at_oracle(&[*edge], z).unwrap_or(edge.a[1]);
        let endpoint = match side {
            Side::Above => {
                if edge.a[0] > edge.b[0] {
                    edge.a[1]
                } else {
                    edge.b[1]
                }
            }
            Side::Below => {
                if edge.a[0] < edge.b[0] {
                    edge.a[1]
                } else {
                    edge.b[1]
                }
            }
        };
        let local = clipped.max(endpoint);
        best = Some(best.map_or(local, |b: f64| b.max(local)));
    }
    best
}

fn hidden_faces_oracle(edges: &[Segment]) -> Vec<(usize, f64)> {
    let mut hidden = Vec::new();
    for (index, edge) in edges.iter().enumerate() {
        let mid = edge.midpoint();
        let (z, r) = (mid[0], mid[1]);
        if r <= EPS {
            continue;
        }
        let outer = radius_at_oracle(edges, z).is_some_and(|max| r >= max - EPS);
        if !outer {
            continue;
        }
        let hidden_up =
            max_radius_beyond_oracle(edges, z, Side::Above).is_some_and(|max| max > r + EPS);
        let hidden_down =
            max_radius_beyond_oracle(edges, z, Side::Below).is_some_and(|max| max > r + EPS);
        if hidden_up && hidden_down {
            hidden.push((index, TAU * r * edge.length()));
        }
    }
    hidden
}

fn assert_wall_eq(a: Option<(f64, usize, usize)>, b: Option<(f64, usize, usize)>) {
    match (a, b) {
        (None, None) => {}
        (Some((da, ia, ja)), Some((db, ib, jb))) => {
            assert!((da - db).abs() < 1e-12);
            assert_eq!(ia, ib);
            assert_eq!(ja, jb);
        }
        _ => panic!("wall mismatch: {a:?} vs {b:?}"),
    }
}

fn assert_hidden_eq(a: &[(usize, f64)], b: &[(usize, f64)]) {
    assert_eq!(a.len(), b.len());
    for (x, y) in a.iter().zip(b.iter()) {
        assert_eq!(x.0, y.0);
        assert!((x.1 - y.1).abs() < 1e-9);
    }
}

#[test]
fn thinnest_wall_matches_oracle_on_comb_and_edge_cases() {
    let empty: [Point; 0] = [];
    assert_wall_eq(thinnest_wall(&empty), thinnest_wall_oracle(&empty));
    let bowtie = [[0.0, 0.0], [10.0, 10.0], [10.0, 0.0], [0.0, 10.0]];
    assert_wall_eq(thinnest_wall(&bowtie), thinnest_wall_oracle(&bowtie));
    let mut comb = Vec::new();
    let mut x = 0.0;
    for s in 0..40_usize {
        let wall = if s == 35 { 1.1 } else { 1.8 };
        let gap = 0.4;
        comb.push([x, 24.0]);
        comb.push([x + wall, 24.0]);
        comb.push([x + wall, 4.0]);
        comb.push([x + wall + gap, 4.0]);
        x += wall + gap;
    }
    comb.push([x, 0.0]);
    comb.push([0.0, 0.0]);
    assert_wall_eq(thinnest_wall(&comb), thinnest_wall_oracle(&comb));
    let mut rev = comb.clone();
    rev.reverse();
    assert_wall_eq(thinnest_wall(&rev), thinnest_wall_oracle(&rev));
}

#[test]
fn hidden_faces_match_oracle_on_stepped_revolve() {
    let mut profile = vec![[0.0, 0.0]];
    let mut z = 0.0;
    for s in 0..40_usize {
        let r_base = 15.0 + f64::from(u32::try_from((s * 5) % 9).unwrap_or(0)) * 2.0;
        let groove = if s % 4 == 1 { 5.0 } else { r_base };
        profile.push([z, r_base]);
        profile.push([z + 2.0, r_base]);
        profile.push([z + 2.0, groove]);
        profile.push([z + 4.0, groove]);
        z += 4.0;
    }
    profile.push([z, 0.0]);
    let edges = segments(&profile);
    assert_hidden_eq(&hidden_faces_edges(&edges), &hidden_faces_oracle(&edges));
}

#[test]
fn side_holes_match_oracle_order_and_filtering() {
    let profile = vec![
        [0.0, 0.0],
        [100.0, 0.0],
        [100.0, 10.0],
        [20.0, 10.0],
        [20.0, 20.0],
        [0.0, 20.0],
    ];
    let features = vec![
        Feature {
            id: "axial".to_owned(),
            origin: [10.0, 5.0, 0.0],
            axis: [0.0, 0.0, 1.0],
            operations: vec![FeatureOp::Drill {
                diameter: 4.0,
                depth: 10.0,
            }],
        },
        Feature {
            id: "inside_side".to_owned(),
            origin: [50.0, 5.0, 0.0],
            axis: [1.0, 0.0, 0.0],
            operations: vec![FeatureOp::Drill {
                diameter: 4.0,
                depth: 10.0,
            }],
        },
        Feature {
            id: "outside_side".to_owned(),
            origin: [50.0, 15.0, 0.0],
            axis: [1.0, 0.0, 0.0],
            operations: vec![FeatureOp::Drill {
                diameter: 4.0,
                depth: 10.0,
            }],
        },
    ];
    let part = ArcPart {
        name: "plate".to_owned(),
        kind: "plate".to_owned(),
        sections: vec![Section::Extrude {
            depth: 5.0,
            z_start: 0.0,
            profile,
        }],
        features,
    };
    let found = part.side_holes([0.0, 0.0, 1.0]);
    let ids: Vec<&str> = found.iter().map(|h| h.feature.as_str()).collect();
    assert_eq!(ids, ["inside_side"]);
}
