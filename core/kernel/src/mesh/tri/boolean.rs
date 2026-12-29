use std::collections::BTreeMap;
use std::f64::consts::PI;

use crate::geom::{Aabb3, Vec3};

use crate::mesh::tri::boolean_split::{split_mesh_against, TaggedTri};
use crate::mesh::error::MeshError;
use crate::mesh::spatial::lbvh::Lbvh;
use crate::mesh::tri::mesh::TriMesh;
use crate::mesh::tri::tri_math::{
    point_in_triangle_3d, solid_angle_triangle, triangle_area, triangle_centroid,
    triangle_unit_normal,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoolOp {
    Union,
    Difference,
    Intersection,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TriClass {
    Inside,
    Outside,
    CoplanarSame,
    CoplanarOpp,
}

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

fn classify_triangle(
    tri: [Vec3; 3],
    other: &TriMesh,
    other_bvh: &Lbvh,
    on_tol: f64,
) -> Result<TriClass, MeshError> {
    let centroid = triangle_centroid(tri);
    let Some(normal) = triangle_unit_normal(tri) else {
        return Ok(TriClass::Outside);
    };
    let probe = Aabb3::try_new(
        centroid - Vec3::new(on_tol, on_tol, on_tol),
        centroid + Vec3::new(on_tol, on_tol, on_tol),
    )?;
    let near = other_bvh.find_clashes_against(probe);
    for ti in near {
        let (other_tri, _) = other.triangle(ti)?;
        if let Some(other_n) = triangle_unit_normal(other_tri) {
            let align = normal.dot(other_n);
            if align.abs() > 1.0 - 1e-5 && point_in_triangle_3d(centroid, other_tri, on_tol) {
                return if align > 0.0 {
                    Ok(TriClass::CoplanarSame)
                } else {
                    Ok(TriClass::CoplanarOpp)
                };
            }
        }
    }
    let hit = other_bvh.min_distance_to_point(other, centroid)?;
    if hit.distance <= on_tol {
        let (other_tri, _) = other.triangle(hit.triangle_index)?;
        if let Some(other_n) = triangle_unit_normal(other_tri) {
            let align = normal.dot(other_n);
            if align.abs() > 1.0 - 1e-5 {
                return if align > 0.0 {
                    Ok(TriClass::CoplanarSame)
                } else {
                    Ok(TriClass::CoplanarOpp)
                };
            }
        }
    }
    if is_point_inside_mesh(centroid, other, other_bvh)? {
        Ok(TriClass::Inside)
    } else {
        Ok(TriClass::Outside)
    }
}

fn keep_from_a(op: BoolOp, class: TriClass) -> bool {
    match op {
        BoolOp::Union => matches!(class, TriClass::Outside | TriClass::CoplanarSame),
        BoolOp::Difference => matches!(class, TriClass::Outside | TriClass::CoplanarOpp),
        BoolOp::Intersection => matches!(class, TriClass::Inside | TriClass::CoplanarSame),
    }
}

fn keep_from_b(op: BoolOp, class: TriClass) -> Option<bool> {
    match op {
        BoolOp::Union => matches!(class, TriClass::Outside).then_some(false),
        BoolOp::Difference => matches!(class, TriClass::Inside).then_some(true),
        BoolOp::Intersection => matches!(class, TriClass::Inside).then_some(false),
    }
}

fn quantize_coord(v: f64, inv_eps: f64) -> i64 {
    let scaled = (v * inv_eps).round();
    if !scaled.is_finite() {
        return 0;
    }
    let clamped = scaled.clamp(-9.0e15, 9.0e15);
    let mag = clamped.abs();
    if mag < 1.0 {
        return 0;
    }
    let bits = mag.to_bits();
    let exp_bits = (bits >> 52) & 0x7ff;
    if !(1023..=1075).contains(&exp_bits) {
        return 0;
    }
    let mant = (1_u64 << 52) | (bits & 0x000f_ffff_ffff_ffff);
    let shift = 1075 - exp_bits;
    let Ok(signed) = i64::try_from(mant >> shift) else {
        return 0;
    };
    if clamped < 0.0 { -signed } else { signed }
}

fn weld_and_build(
    tris: Vec<TaggedTri>,
    weld_eps: f64,
    min_area: f64,
) -> Result<TriMesh, MeshError> {
    let mut mesh = TriMesh::default();
    let mut table: BTreeMap<(i64, i64, i64), u32> = BTreeMap::new();
    let inv_eps = 1.0 / weld_eps;
    for item in tris {
        if triangle_area(item.verts) <= min_area {
            continue;
        }
        let mut idx = [0_u32; 3];
        for (k, &p) in item.verts.iter().enumerate() {
            let key = (
                quantize_coord(p.x, inv_eps),
                quantize_coord(p.y, inv_eps),
                quantize_coord(p.z, inv_eps),
            );
            let vi = if let Some(&existing) = table.get(&key) {
                existing
            } else {
                let created = mesh.push_vertex(p)?;
                let _ = table.insert(key, created);
                created
            };
            if let Some(slot) = idx.get_mut(k) {
                *slot = vi;
            }
        }
        if idx[0] != idx[1] && idx[1] != idx[2] && idx[2] != idx[0] {
            mesh.push_triangle(idx, item.topo)?;
        }
    }
    mesh.validate_buffers()?;
    Ok(mesh)
}

pub fn boolean_meshes(a: &TriMesh, b: &TriMesh, op: BoolOp) -> Result<TriMesh, MeshError> {
    a.validate_buffers()?;
    b.validate_buffers()?;
    if a.triangle_count() == 0 {
        return match op {
            BoolOp::Union => Ok(b.clone()),
            BoolOp::Difference | BoolOp::Intersection => Ok(TriMesh::default()),
        };
    }
    if b.triangle_count() == 0 {
        return match op {
            BoolOp::Union | BoolOp::Difference => Ok(a.clone()),
            BoolOp::Intersection => Ok(TriMesh::default()),
        };
    }
    let aabb_a = a.aabb()?;
    let aabb_b = b.aabb()?;
    let scale = aabb_a.union(aabb_b).extents().norm().max(1e-6);
    let dist_tol = scale * 1e-9;
    let on_tol = scale * 1e-7;
    let weld_eps = scale * 1e-8;
    let min_area = scale * scale * 1e-13;

    let bvh_a = Lbvh::from_mesh(a)?;
    let bvh_b = Lbvh::from_mesh(b)?;

    let split_a = split_mesh_against(a, b, &bvh_b, dist_tol, min_area)?;
    let split_b = split_mesh_against(b, a, &bvh_a, dist_tol, min_area)?;

    let mut kept = Vec::with_capacity(split_a.len() + split_b.len());
    for item in split_a {
        let class = classify_triangle(item.verts, b, &bvh_b, on_tol)?;
        if keep_from_a(op, class) {
            kept.push(item);
        }
    }
    for item in split_b {
        let class = classify_triangle(item.verts, a, &bvh_a, on_tol)?;
        if let Some(flip) = keep_from_b(op, class) {
            let verts = if flip {
                [item.verts[0], item.verts[2], item.verts[1]]
            } else {
                item.verts
            };
            kept.push(TaggedTri { verts, topo: item.topo });
        }
    }
    weld_and_build(kept, weld_eps, min_area)
}
