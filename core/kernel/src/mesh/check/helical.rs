use std::f64::consts::TAU;

use crate::geom::Vec3;
use crate::mesh::check::axes::principal_cylinder_axis;
use crate::mesh::check::depth::CLASH_M;
use crate::mesh::check::sweep::{Leg, Mover, body_blocked_by};
use crate::mesh::error::MeshError;
use crate::mesh::tri::mesh::TriMesh;

const HELIX_STEPS: usize = 16;
const ISO261_COARSE: [(f64, f64); 15] = [
    (1.6, 0.35),
    (2.0, 0.40),
    (2.5, 0.45),
    (3.0, 0.50),
    (4.0, 0.70),
    (5.0, 0.80),
    (6.0, 1.00),
    (8.0, 1.25),
    (10.0, 1.50),
    (12.0, 1.75),
    (14.0, 2.00),
    (16.0, 2.00),
    (20.0, 2.50),
    (24.0, 3.00),
    (30.0, 3.50),
];

#[derive(Debug, Clone, Copy)]
pub(super) struct FastenerSpec {
    pub(super) axis: Vec3,
    pub(super) origin: Vec3,
    pub(super) pitch_m: f64,
    pub(super) shank_r: f64,
    pub(super) length_m: f64,
}

#[must_use]
pub(super) fn iso261_coarse_pitch_m(diameter_m: f64) -> f64 {
    let d_mm = diameter_m * 1000.0;
    let mut best = None;
    for (nom, pitch) in ISO261_COARSE {
        let err = (d_mm - nom).abs();
        if err <= nom * 0.12 && best.is_none_or(|(prev_err, _)| err < prev_err) {
            best = Some((err, pitch));
        }
    }
    let p_mm = best.map_or_else(|| (d_mm * 0.15).max(0.2), |(_, p)| p);
    p_mm * 1e-3
}

pub(super) fn detect_fastener(mesh: &TriMesh) -> Result<Option<FastenerSpec>, MeshError> {
    let Some(axis) = principal_cylinder_axis(mesh)? else {
        return Ok(None);
    };
    let origin = mesh.aabb()?.center();
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    let mut radii = Vec::with_capacity(mesh.xs.len());
    for ((&x, &y), &z) in mesh.xs.iter().zip(&mesh.ys).zip(&mesh.zs) {
        let rel = Vec3::new(x, y, z) - origin;
        let along = rel.dot(axis);
        lo = lo.min(along);
        hi = hi.max(along);
        let rad = (rel - axis.scale(along)).norm();
        if rad > 1e-6 && rad.is_finite() {
            radii.push(rad);
        }
    }
    if radii.len() < 6 || !lo.is_finite() || !hi.is_finite() {
        return Ok(None);
    }
    radii.sort_by(f64::total_cmp);
    let r_max = radii.last().copied().unwrap_or(0.0);
    let idx = radii.len() / 3;
    let r_shank = radii.get(idx).copied().unwrap_or(r_max);
    let length_m = hi - lo;
    let d_shank = 2.0 * r_shank;
    if r_max <= 1e-4 || d_shank <= 1e-4 {
        return Ok(None);
    }
    let stepped = r_max > r_shank * 1.08 && length_m >= d_shank * 0.7;
    let slender = length_m >= r_max * 2.4;
    if !stepped && !slender {
        return Ok(None);
    }
    let pitch_m = iso261_coarse_pitch_m(d_shank);
    Ok(Some(FastenerSpec {
        axis,
        origin,
        pitch_m,
        shank_r: r_shank,
        length_m,
    }))
}

fn rotate_around(v: Vec3, axis: Vec3, theta: f64) -> Vec3 {
    let (s, c) = theta.sin_cos();
    v.scale(c) + axis.cross(v).scale(s) + axis.scale(axis.dot(v) * (1.0 - c))
}

fn helical_point(p: Vec3, origin: Vec3, axis: Vec3, dir: Vec3, pitch_m: f64, theta: f64) -> Vec3 {
    let rel = p - origin;
    let turned = rotate_around(rel, axis, theta);
    origin + turned + dir.scale(pitch_m * theta / TAU)
}

pub(super) fn try_unthread(
    mover: &Mover,
    spec: &FastenerSpec,
    blockers: &[&Mover],
    reach: f64,
) -> Result<Option<Vec3>, MeshError> {
    let travel = spec.length_m.min(reach).max(spec.pitch_m);
    let total_theta = (travel / spec.pitch_m.max(1e-5)) * TAU;
    let max_theta = total_theta.min(4.0 * TAU);
    let samples = mover.samples();
    for dir in [spec.axis, -spec.axis] {
        let mut ok = true;
        'steps: for step in 1..=HELIX_STEPS {
            let frac = f64::from(u32::try_from(step).unwrap_or(1))
                / f64::from(u32::try_from(HELIX_STEPS).unwrap_or(1));
            let theta = max_theta * frac;
            for &p in samples {
                let rel = p - spec.origin;
                let r_perp = (rel - spec.axis.scale(rel.dot(spec.axis))).norm();
                let is_head = r_perp > spec.shank_r + CLASH_M;
                let q = helical_point(p, spec.origin, spec.axis, dir, spec.pitch_m, theta);
                for blocker in blockers {
                    let depth = blocker.point_depth(q)?;
                    let limit = if is_head { CLASH_M } else { CLASH_M * 1.5 };
                    if depth > limit {
                        ok = false;
                        break 'steps;
                    }
                }
            }
        }
        if ok {
            let end_shift = dir.scale(spec.pitch_m * max_theta / TAU);
            for blocker in blockers {
                if body_blocked_by(mover, blocker, Leg { from: end_shift, dir, long: reach })? {
                    ok = false;
                    break;
                }
            }
        }
        if ok {
            return Ok(Some(dir));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::TopoId;

    fn make_cyl(z0: f64, z1: f64, r: f64, segs: usize) -> TriMesh {
        let mut xs = Vec::new();
        let mut ys = Vec::new();
        let mut zs = Vec::new();
        let n = f64::from(u32::try_from(segs).unwrap_or(1));
        for z in [z0, z1] {
            for j in 0..segs {
                let (s, c) = (TAU * f64::from(u32::try_from(j).unwrap_or(0)) / n).sin_cos();
                xs.push(r * c);
                ys.push(r * s);
                zs.push(z);
            }
        }
        let mut indices = Vec::new();
        let mut topo_tags = Vec::new();
        let s = u32::try_from(segs).unwrap_or(0);
        for j in 1..segs.saturating_sub(1) {
            let ju = u32::try_from(j).unwrap_or(0);
            indices.push([0, ju + 1, ju]);
            topo_tags.push(TopoId::from_bytes([1; 32]));
            indices.push([s, s + ju, s + ju + 1]);
            topo_tags.push(TopoId::from_bytes([2; 32]));
        }
        for j in 0..segs {
            let ju = u32::try_from(j).unwrap_or(0);
            let j2 = u32::try_from((j + 1) % segs).unwrap_or(0);
            indices.push([ju, j2, s + j2]);
            topo_tags.push(TopoId::from_bytes([3; 32]));
            indices.push([ju, s + j2, s + ju]);
            topo_tags.push(TopoId::from_bytes([3; 32]));
        }
        TriMesh { xs, ys, zs, indices, topo_tags }
    }

    #[test]
    fn iso261_pitch_and_helical_unthread_clear() {
        assert!((iso261_coarse_pitch_m(0.008) - 0.00125).abs() < 1e-7);
        assert!((iso261_coarse_pitch_m(0.006) - 0.001).abs() < 1e-7);
        let bolt = make_cyl(0.0, 0.025, 0.004, 16);
        let spec = detect_fastener(&bolt).ok().flatten();
        assert!(spec.is_some());
        if let Some(spec) = spec
            && let Ok(mover) = Mover::new(bolt)
        {
            let dir = try_unthread(&mover, &spec, &[], 0.1).ok().flatten();
            assert!(dir.is_some());
        }
    }
}
