use std::f64::consts::PI;

use crate::geom::{Aabb3, Vec3};

use crate::mesh::check::axes::{SAME_AXIS_COS, body_axes};
use crate::mesh::check::depth::{CLASH_M, Solid};
use crate::mesh::error::MeshError;
use crate::mesh::spatial::lbvh::Lbvh;
use crate::mesh::tri::mesh::TriMesh;
use crate::mesh::tri::tri_math::{triangle_area, triangle_centroid, triangle_unit_normal};

const DEFAULT_DIRECTIONS: usize = 64;
const FACE_DIRECTIONS: usize = 8;
const SAMPLES: usize = 600;
const NEAR_CORNER: f64 = 0.02;
const GRAZE_DOT_EPS: f64 = 1e-4;
const MIN_HIT_T: f64 = 1e-5;

#[must_use]
pub fn fibonacci_sphere_directions(count: usize) -> Vec<Vec3> {
    if count == 0 {
        return Vec::new();
    }
    let golden_angle = PI * (3.0 - 5.0_f64.sqrt());
    let Ok(count_u32) = u32::try_from(count) else {
        return Vec::new();
    };
    let denom = f64::from(count_u32);
    let mut dirs = Vec::with_capacity(count);
    for i in 0..count {
        let Ok(i_u32) = u32::try_from(i) else {
            break;
        };
        let fi = f64::from(i_u32);
        let y = 1.0 - (2.0 * fi + 1.0) / denom;
        let r = (1.0 - y * y).max(0.0).sqrt();
        let theta = golden_angle * fi;
        let raw = Vec3::new(r * theta.cos(), y, r * theta.sin());
        if let Ok(unit) = raw.try_normalize() {
            dirs.push(unit);
        }
    }
    dirs
}

pub(super) struct Mover {
    pub(super) mesh: TriMesh,
    bvh: Lbvh,
    pub(super) aabb: Aabb3,
    samples: Vec<Vec3>,
}

impl Mover {
    pub(super) fn new(mesh: TriMesh) -> Result<Self, MeshError> {
        let aabb = mesh.aabb()?;
        let bvh = Lbvh::from_mesh(&mesh)?;
        let solid = Solid { mesh: &mesh, bvh: &bvh, aabb };
        let samples = collect_samples(&solid, SAMPLES)?;
        Ok(Self { mesh, bvh, aabb, samples })
    }

    pub(super) fn samples(&self) -> &[Vec3] {
        &self.samples
    }

    pub(super) fn point_depth(&self, point: Vec3) -> Result<f64, MeshError> {
        let solid = Solid {
            mesh: &self.mesh,
            bvh: &self.bvh,
            aabb: self.aabb,
        };
        solid.depth(point)
    }
}

fn collect_samples(solid: &Solid<'_>, max_samples: usize) -> Result<Vec<Vec3>, MeshError> {
    let count = solid.mesh.triangle_count();
    let stride = (count / max_samples.max(1)).max(1);
    let mut out = Vec::new();
    for index in (0..count).step_by(stride) {
        let (tri, _) = solid.mesh.triangle(index)?;
        let middle = triangle_centroid(tri);
        if solid.real(tri, middle)? {
            out.push(middle);
            out.extend(tri.map(|corner| corner + (middle - corner).scale(NEAR_CORNER)));
        }
    }
    Ok(out)
}

pub(super) fn main_directions() -> Vec<Vec3> {
    let mut dirs = Vec::with_capacity(DEFAULT_DIRECTIONS + 6);
    for axis in [Vec3::UNIT_Z, Vec3::UNIT_X, Vec3::UNIT_Y] {
        dirs.extend([axis, -axis]);
    }
    dirs.extend(fibonacci_sphere_directions(DEFAULT_DIRECTIONS));
    dirs
}

pub(super) fn face_directions(mesh: &TriMesh, known: &[Vec3]) -> Result<Vec<Vec3>, MeshError> {
    let mut faces: Vec<(Vec3, f64)> = Vec::new();
    for index in 0..mesh.triangle_count() {
        let (tri, _) = mesh.triangle(index)?;
        let Some(normal) = triangle_unit_normal(tri) else {
            continue;
        };
        let size = triangle_area(tri);
        match faces.iter_mut().find(|(way, _)| way.dot(normal) > SAME_AXIS_COS) {
            Some((_, area)) => *area += size,
            None => faces.push((normal, size)),
        }
    }
    faces.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut out = body_axes(mesh, known)?;
    for (way, _) in faces {
        if out.len() >= FACE_DIRECTIONS {
            break;
        }
        if known.iter().chain(out.iter()).all(|dir| dir.dot(way) <= SAME_AXIS_COS) {
            out.push(way);
        }
    }
    Ok(out)
}

fn next_hit(
    from: Vec3,
    dir: Vec3,
    target: &Mover,
    left: f64,
) -> Result<Option<(f64, bool)>, MeshError> {
    let mut gone = 0.0;
    while gone < left {
        let start = from + dir.scale(gone);
        let Some(hit) = target
            .bvh
            .raycast(&target.mesh, start, dir, left - gone)?
        else {
            return Ok(None);
        };
        let (tri, _) = target.mesh.triangle(hit.triangle_index)?;
        let facing = triangle_unit_normal(tri).map_or(0.0, |normal| normal.dot(dir));
        if facing.abs() > GRAZE_DOT_EPS {
            return Ok(Some((gone + hit.distance, facing < 0.0)));
        }
        gone += hit.distance + MIN_HIT_T;
    }
    Ok(None)
}

fn ray_blocked(
    origin: Vec3,
    dir: Vec3,
    target: &Mover,
    sweep_len: f64,
) -> Result<bool, MeshError> {
    let solid = Solid {
        mesh: &target.mesh,
        bvh: &target.bvh,
        aabb: target.aabb,
    };
    let mut entered = 0.0;
    let mut gone = 0.0;
    while let Some((step, enters)) =
        next_hit(origin + dir.scale(gone), dir, target, sweep_len - gone)?
    {
        let at = gone + step;
        if enters {
            entered = at;
        } else {
            let middle = origin + dir.scale(f64::midpoint(entered, at));
            if solid.depth(middle)? > CLASH_M {
                return Ok(true);
            }
        }
        gone = at + MIN_HIT_T;
        if gone >= sweep_len {
            return Ok(false);
        }
    }
    Ok(solid.depth(origin + dir.scale(sweep_len))? > CLASH_M)
}

#[derive(Clone, Copy)]
pub(super) struct Leg {
    pub(super) from: Vec3,
    pub(super) dir: Vec3,
    pub(super) long: f64,
}

pub(super) fn body_blocked_by(mover: &Mover, blocker: &Mover, leg: Leg) -> Result<bool, MeshError> {
    let Leg { from, dir, long } = leg;
    let start = Aabb3::try_new(mover.aabb.min + from, mover.aabb.max + from)?;
    let delta = dir.scale(long);
    let end = Aabb3::try_new(start.min + delta, start.max + delta)?;
    if !start.union(end).intersects(blocker.aabb) {
        return Ok(false);
    }
    for &p in &mover.samples {
        if ray_blocked(p + from, dir, blocker, long)? {
            return Ok(true);
        }
    }
    for &q in &blocker.samples {
        if ray_blocked(q - from, -dir, mover, long)? {
            return Ok(true);
        }
    }
    Ok(false)
}
