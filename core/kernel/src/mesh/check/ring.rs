use std::f64::consts::{PI, TAU};

use crate::geom::Vec3;
use crate::mesh::check::axes::principal_cylinder_axis;
use crate::mesh::check::sweep::face_directions;
use crate::mesh::error::MeshError;
use crate::mesh::tri::mesh::TriMesh;

const SLIM: f64 = 0.55;
const FLAT: f64 = 2.5;
const ROUND: f64 = 0.98;
const RIM: f64 = 0.22;
const GIVES: f64 = 0.10;
const SPLIT_GAP_RAD: f64 = 2.0 * PI / 180.0;

struct Ring {
    middle: Vec3,
    low: f64,
    high: f64,
}

fn points(mesh: &TriMesh) -> impl Iterator<Item = Vec3> {
    let across = mesh.xs.iter().zip(&mesh.ys).zip(&mesh.zs);
    across.map(|((x, y), z)| Vec3::new(*x, *y, *z))
}

fn ortho_basis(axis: Vec3) -> (Vec3, Vec3) {
    let seed = if axis.x.abs() < 0.8 {
        Vec3::UNIT_X
    } else {
        Vec3::UNIT_Y
    };
    let u = axis.cross(seed).try_normalize().unwrap_or(Vec3::UNIT_X);
    let v = axis.cross(u).try_normalize().unwrap_or(Vec3::UNIT_Y);
    (u, v)
}

fn has_open_gap(mesh: &TriMesh, middle: Vec3, axis: Vec3) -> bool {
    let (u, v) = ortho_basis(axis);
    let mut angles: Vec<f64> = points(mesh)
        .filter_map(|p| {
            let rel = p - middle;
            let rad = rel - axis.scale(rel.dot(axis));
            (rad.norm() > 1e-6).then(|| rad.dot(v).atan2(rad.dot(u)))
        })
        .collect();
    if angles.len() < 6 {
        return false;
    }
    angles.sort_by(f64::total_cmp);
    let mut max_gap = 0.0_f64;
    for pair in angles.windows(2) {
        if let [a, b] = *pair {
            max_gap = max_gap.max(b - a);
        }
    }
    if let (Some(&first), Some(&last)) = (angles.first(), angles.last()) {
        max_gap = max_gap.max(TAU - (last - first));
    }
    max_gap > SPLIT_GAP_RAD
}

fn ring(mesh: &TriMesh, axis: Vec3) -> Option<Ring> {
    let own = mesh.aabb().ok()?.center();
    let (mut from, mut to) = (f64::INFINITY, f64::NEG_INFINITY);
    let (mut low, mut high) = (f64::INFINITY, 0.0_f64);
    for point in points(mesh) {
        let along = (point - own).dot(axis);
        from = from.min(along);
        to = to.max(along);
        let out = (point - own - axis.scale(along)).norm();
        low = low.min(out);
        high = high.max(out);
    }
    let wall = high - low;
    let slim = low > 0.0 && wall > 0.0 && wall <= low * SLIM && to - from <= wall * FLAT;
    if !slim {
        return None;
    }
    let out = |point: Vec3| (point - own - axis.scale((point - own).dot(axis))).norm();
    let rims = points(mesh).map(out).all(|far| (far - low).min(high - far) <= wall * RIM);
    if !rims {
        return None;
    }
    if has_open_gap(mesh, own, axis) {
        return Some(Ring { middle: own, low, high });
    }
    let round = (0..mesh.triangle_count()).all(|index| {
        mesh.triangle(index).is_ok_and(|([a, b, c], _)| {
            [(a, b), (b, c), (c, a)].into_iter().all(|(a, b)| out((a + b).scale(0.5)) >= low * ROUND)
        })
    });
    round.then_some(Ring { middle: own, low, high })
}

fn opened(mesh: &TriMesh, axis: Vec3, ring: &Ring, by: f64) -> TriMesh {
    let mut out = mesh.clone();
    let moved = points(mesh).map(|point| {
        let along = axis.scale((point - ring.middle).dot(axis));
        let across = point - ring.middle - along;
        let norm = across.norm();
        if norm <= 1e-12 {
            point
        } else {
            ring.middle + along + across.scale(((norm + by) / norm).max(0.05))
        }
    });
    let spots = out.xs.iter_mut().zip(&mut out.ys).zip(&mut out.zs);
    for (((x, y), z), point) in spots.zip(moved) {
        (*x, *y, *z) = (point.x, point.y, point.z);
    }
    out
}

pub(super) fn sprung(mesh: &TriMesh) -> Result<Option<(Vec3, [TriMesh; 2])>, MeshError> {
    let mut candidates = Vec::new();
    if let Some(axis) = principal_cylinder_axis(mesh)? {
        candidates.push(axis);
    }
    if let Some(axis) = face_directions(mesh, &[])?.into_iter().next() {
        candidates.push(axis);
    }
    for axis in candidates {
        if let Some(found) = ring(mesh, axis) {
            let by = (found.low * GIVES).min((found.high - found.low) * 0.45);
            return Ok(Some((axis, [by, -by].map(|delta| opened(mesh, axis, &found, delta)))));
        }
    }
    Ok(None)
}
