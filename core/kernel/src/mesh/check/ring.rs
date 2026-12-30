use crate::geom::Vec3;

use crate::mesh::check::sweep::face_directions;
use crate::mesh::error::MeshError;
use crate::mesh::tri::mesh::TriMesh;

const SLIM: f64 = 0.5;
const FLAT: f64 = 0.7;
const ROUND: f64 = 0.98;
const RIM: f64 = 0.15;
const GIVES: f64 = 0.08;

struct Ring {
    middle: Vec3,
    low: f64,
    high: f64,
}

fn points(mesh: &TriMesh) -> impl Iterator<Item = Vec3> {
    let across = mesh.xs.iter().zip(&mesh.ys).zip(&mesh.zs);
    across.map(|((x, y), z)| Vec3::new(*x, *y, *z))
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
    let slim = low > 0.0 && wall <= low * SLIM && to - from <= wall * FLAT;
    if !slim {
        return None;
    }
    let out = |point: Vec3| (point - own - axis.scale((point - own).dot(axis))).norm();
    let rims = points(mesh).map(out).all(|far| (far - low).min(high - far) <= wall * RIM);
    let round = (0..mesh.triangle_count()).all(|index| {
        mesh.triangle(index).is_ok_and(|([a, b, c], _)| {
            [(a, b), (b, c), (c, a)].into_iter().all(|(a, b)| out((a + b).scale(0.5)) >= low * ROUND)
        })
    });
    (rims && round).then_some(Ring { middle: own, low, high })
}

fn opened(mesh: &TriMesh, axis: Vec3, ring: &Ring, by: f64) -> TriMesh {
    let mut out = mesh.clone();
    let moved = points(mesh).map(|point| {
        let along = axis.scale((point - ring.middle).dot(axis));
        let across = point - ring.middle - along;
        ring.middle + along + across.scale((across.norm() + by) / across.norm())
    });
    let spots = out.xs.iter_mut().zip(&mut out.ys).zip(&mut out.zs);
    for (((x, y), z), point) in spots.zip(moved) {
        (*x, *y, *z) = (point.x, point.y, point.z);
    }
    out
}

pub(super) fn sprung(mesh: &TriMesh) -> Result<Option<(Vec3, [TriMesh; 2])>, MeshError> {
    let Some(axis) = face_directions(mesh, &[])?.into_iter().next() else {
        return Ok(None);
    };
    Ok(ring(mesh, axis).map(|ring| {
        let by = (ring.low * GIVES).min((ring.high - ring.low) / 2.0);
        (axis, [by, -by].map(|by| opened(mesh, axis, &ring, by)))
    }))
}
