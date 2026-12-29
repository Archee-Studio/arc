use std::f64::consts::PI;

use crate::geom::Vec3;

use crate::mesh::error::MeshError;
use crate::mesh::spatial::lbvh::Lbvh;
use crate::mesh::tri::mesh::TriMesh;
use crate::mesh::tri::tri_math::{solid_angle_triangle, triangle_unit_normal};

const RAY_DIRS: [Vec3; 7] = [
    Vec3::new(0.873_141, 0.314_159, 0.372_913),
    Vec3::new(-0.577_123, 0.712_891, 0.398_541),
    Vec3::new(0.241_987, -0.648_321, 0.721_903),
    Vec3::new(-0.791_234, -0.412_345, 0.451_678),
    Vec3::new(0.412_678, 0.891_234, -0.189_234),
    Vec3::new(-0.331_456, 0.198_765, -0.922_341),
    Vec3::new(0.619_283, -0.528_192, -0.580_912),
];

fn count_ray_parity(
    point: Vec3,
    dir: Vec3,
    mesh: &TriMesh,
    bvh: &Lbvh,
    max_t: f64,
    step_eps: f64,
) -> Result<Option<bool>, MeshError> {
    let unit_dir = dir.try_normalize()?;
    let mut origin = point;
    let mut remaining = max_t;
    let mut hits = 0_usize;
    let mut guard = 0_usize;
    while guard < 1024 {
        guard += 1;
        let Some(hit) = bvh.raycast(mesh, origin, unit_dir, remaining)? else {
            return Ok(Some(hits % 2 == 1));
        };
        let (tri, _) = mesh.triangle(hit.triangle_index)?;
        let Some(normal) = triangle_unit_normal(tri) else {
            return Ok(None);
        };
        if normal.dot(unit_dir).abs() < 1e-4 {
            return Ok(None);
        }
        hits += 1;
        let advance = hit.distance + step_eps;
        if advance >= remaining {
            return Ok(Some(hits % 2 == 1));
        }
        origin = origin + unit_dir.scale(advance);
        remaining -= advance;
    }
    Ok(None)
}

fn winding_is_inside(point: Vec3, mesh: &TriMesh) -> Result<bool, MeshError> {
    let mut total_omega = 0.0_f64;
    for ti in 0..mesh.triangle_count() {
        let (tri, _) = mesh.triangle(ti)?;
        total_omega += solid_angle_triangle(point, tri);
    }
    let winding = total_omega / (4.0 * PI);
    Ok(winding > 0.5)
}

pub fn is_point_inside_mesh(
    point: Vec3,
    mesh: &TriMesh,
    bvh: &Lbvh,
) -> Result<bool, MeshError> {
    let bounds = mesh.aabb()?;
    if !bounds.contains_point(point) {
        return Ok(false);
    }
    let diag = bounds.extents().norm().max(1e-6);
    let max_t = diag * 2.5;
    let step_eps = diag * 1e-8;
    let mut inside_votes = 0_usize;
    let mut outside_votes = 0_usize;
    for dir in RAY_DIRS {
        if let Some(is_in) = count_ray_parity(point, dir, mesh, bvh, max_t, step_eps)? {
            if is_in {
                inside_votes += 1;
            } else {
                outside_votes += 1;
            }
            if inside_votes >= 4 {
                return Ok(true);
            }
            if outside_votes >= 4 {
                return Ok(false);
            }
        }
    }
    if inside_votes > outside_votes && inside_votes >= 2 {
        return Ok(true);
    }
    if outside_votes > inside_votes && outside_votes >= 2 {
        return Ok(false);
    }
    winding_is_inside(point, mesh)
}
