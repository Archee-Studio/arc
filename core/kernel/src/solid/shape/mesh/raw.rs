use std::f64::consts::TAU;

use earcut::Earcut;

use super::ShapeMesh;
use crate::geom::{Profile2, ProfilePt};
use crate::solid::outline::{Edge, Outline, Point};
use crate::solid::vector::V3;

fn arc_steps(radius: f64, sweep: f64, sag: f64, least: i32) -> i32 {
    let step = 2.0 * (1.0 - (sag / radius.max(sag)).min(0.5)).acos();
    let mut count = least;
    while sweep.abs() / f64::from(count) > step && count < 720 {
        count += least;
    }
    count
}

fn sample_outline_edge(edge: &Edge, sag: f64) -> Vec<Point> {
    let Some(round) = edge.round() else {
        return vec![edge.a];
    };
    let grid = TAU / f64::from(arc_steps(round.radius, TAU, sag, 8));
    let turn = round.sweep.signum();
    let first = round.from * turn / grid;
    let last = first + round.sweep.abs() / grid;
    let mut stop = (first + 1e-6).floor() + 1.0;
    let mut out = vec![edge.a];
    while stop < last - 1e-6 {
        let (sin, cos) = (stop * grid * turn).sin_cos();
        out.push((
            round.radius.mul_add(cos, round.center.0),
            round.radius.mul_add(sin, round.center.1),
        ));
        stop += 1.0;
    }
    out
}

fn signed_area(points: &[Point]) -> f64 {
    let next = points.iter().cycle().skip(1);
    points
        .iter()
        .zip(next)
        .map(|(a, b)| a.0.mul_add(b.1, -(b.0 * a.1)))
        .sum::<f64>()
        / 2.0
}

fn sample_rim(outline: &Outline, sag: f64) -> (Vec<Point>, Vec<usize>) {
    let mut points: Vec<Point> = Vec::new();
    let mut edges: Vec<usize> = Vec::new();
    for (index, edge) in outline.edges().enumerate() {
        let dx = edge.b.0 - edge.a.0;
        let dy = edge.b.1 - edge.a.1;
        if dx.mul_add(dx, dy * dy) < 1e-18 {
            continue;
        }
        for point in sample_outline_edge(&edge, sag) {
            points.push(point);
            edges.push(index);
        }
    }
    if signed_area(&points) < 0.0 && !edges.is_empty() {
        points.reverse();
        edges.reverse();
        edges.rotate_left(1);
    }
    (points, edges)
}

pub(super) fn outline_to_profile(outline: &Outline, sag: f64) -> Option<Profile2> {
    let (pts, _) = sample_rim(outline, sag);
    if pts.len() < 3 {
        return None;
    }
    Some(Profile2::new(
        pts.into_iter().map(|(x, y)| ProfilePt::sharp(x, y)).collect(),
        true,
    ))
}

fn earcut_caps(points: &[Point]) -> Vec<[usize; 3]> {
    let flat: Vec<[f64; 2]> = points.iter().map(|p| [p.0, p.1]).collect();
    let mut found: Vec<usize> = Vec::new();
    Earcut::new().earcut_slice(&flat, &[], &mut found);
    let corner = |index: usize| points.get(index).copied().unwrap_or_default();
    found
        .chunks(3)
        .filter_map(|three| match *three {
            [a, b, c] if signed_area(&[corner(a), corner(b), corner(c)]) > 0.0 => Some([a, b, c]),
            [a, b, c] => Some([a, c, b]),
            _ => None,
        })
        .collect()
}

fn push_face(faces: &mut Vec<[usize; 3]>, on: &mut Vec<usize>, f: [usize; 3], surf: usize) {
    if f[0] != f[1] && f[1] != f[2] && f[2] != f[0] {
        faces.push(f);
        on.push(surf);
    }
}

pub(super) fn build_extrude_raw(outline: &Outline, length: f64, sag: f64) -> Option<ShapeMesh> {
    let (rim_pts, rim_edges) = sample_rim(outline, sag);
    if rim_pts.len() < 3 || length <= 0.0 {
        return None;
    }
    let edge_count = outline.vertices.len();
    let bottom = edge_count;
    let top = edge_count + 1;
    let mut points = Vec::with_capacity(rim_pts.len() * 2);
    let mut low = Vec::with_capacity(rim_pts.len());
    let mut high = Vec::with_capacity(rim_pts.len());
    for &(y, z) in &rim_pts {
        low.push(points.len());
        points.push(V3::new(0.0, y, z));
    }
    for &(y, z) in &rim_pts {
        high.push(points.len());
        points.push(V3::new(length, y, z));
    }
    let mut faces = Vec::new();
    let mut on = Vec::new();
    let sides = low.iter().zip(&high);
    let next = sides.clone().cycle().skip(1);
    for (((a, up), (b, over)), surf) in sides.zip(next).zip(&rim_edges) {
        push_face(&mut faces, &mut on, [*a, *b, *over], *surf);
        push_face(&mut faces, &mut on, [*a, *over, *up], *surf);
    }
    for [a, b, c] in earcut_caps(&rim_pts) {
        let pick = |ring: &[usize], idx: usize| ring.get(idx).copied().unwrap_or(0);
        push_face(&mut faces, &mut on, [pick(&low, a), pick(&low, c), pick(&low, b)], bottom);
        push_face(&mut faces, &mut on, [pick(&high, a), pick(&high, b), pick(&high, c)], top);
    }
    ShapeMesh::from_parts(points, faces, on)
}

pub(super) fn build_turn_raw(outline: &Outline, sweep: f64, sag: f64) -> Option<ShapeMesh> {
    let (rim_pts, rim_edges) = sample_rim(outline, sag);
    if rim_pts.len() < 3 || sweep <= 0.0 {
        return None;
    }
    let reach = outline.bounds().1.1.max(sag);
    let whole = sweep >= TAU - 1e-12;
    let count = arc_steps(reach, sweep, sag, if whole { 24 } else { 2 });
    let step = sweep / f64::from(count);
    let rings = if whole { count } else { count + 1 };
    let mut points = Vec::new();
    let mut grid: Vec<Vec<usize>> = Vec::new();
    let mut hub: Vec<Option<usize>> = vec![None; rim_pts.len()];
    for idx in 0..rings {
        let (sin, cos) = (step * f64::from(idx)).sin_cos();
        let mut ring = Vec::with_capacity(rim_pts.len());
        for (&(x, r), hub_slot) in rim_pts.iter().zip(&mut hub) {
            if r < 1e-9 {
                let id = *hub_slot.get_or_insert_with(|| {
                    let next = points.len();
                    points.push(V3::X * x);
                    next
                });
                ring.push(id);
            } else {
                ring.push(points.len());
                points.push(V3::new(x, r * cos, r * sin));
            }
        }
        grid.push(ring);
    }
    let mut faces = Vec::new();
    let mut on = Vec::new();
    let after = rim_pts.iter().cycle().skip(1);
    let lows: Vec<bool> = rim_pts
        .iter()
        .zip(after)
        .map(|(a, b)| if (a.0 - b.0).abs() > 1e-9 { a.0 < b.0 } else { a.1 < b.1 })
        .collect();
    let spans = if whole { grid.len() } else { grid.len().saturating_sub(1) };
    for (here, there) in grid.iter().zip(grid.iter().cycle().skip(1)).take(spans) {
        let sides = here.iter().zip(there);
        let next = sides.clone().cycle().skip(1);
        for ((((a, up), (b, over)), surf), low) in sides.zip(next).zip(&rim_edges).zip(&lows) {
            if a == up && b == over {
                continue;
            }
            if *low {
                push_face(&mut faces, &mut on, [*a, *b, *over], *surf);
                push_face(&mut faces, &mut on, [*a, *over, *up], *surf);
            } else {
                push_face(&mut faces, &mut on, [*a, *b, *up], *surf);
                push_face(&mut faces, &mut on, [*b, *over, *up], *surf);
            }
        }
    }
    if !whole
        && let (Some(first), Some(last)) = (grid.first(), grid.last())
    {
        let edge_count = outline.vertices.len();
        for [a, b, c] in earcut_caps(&rim_pts) {
            let pick = |ring: &[usize], idx: usize| ring.get(idx).copied().unwrap_or(0);
            push_face(
                &mut faces,
                &mut on,
                [pick(first, a), pick(first, c), pick(first, b)],
                edge_count,
            );
            push_face(
                &mut faces,
                &mut on,
                [pick(last, a), pick(last, b), pick(last, c)],
                edge_count + 1,
            );
        }
    }
    ShapeMesh::from_parts(points, faces, on)
}
