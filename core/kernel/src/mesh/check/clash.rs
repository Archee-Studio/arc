use std::f64::consts::SQRT_2;

use rayon::prelude::*;

use crate::geom::{Aabb3, TopoId, Transform3, Vec3};

use crate::mesh::check::depth::{CLASH_M, Solid, deepest};
use crate::mesh::error::MeshError;
use crate::mesh::spatial::lbvh::Lbvh;
use crate::mesh::tri::mesh::TriMesh;
use crate::mesh::tri::tri_math::{moller_tri_tri, triangle_unit_normal, TriTriHit};

const DUP_POS_TOL: f64 = 1e-4;
const DUP_ROT_TOL: f64 = 1e-3;
const CONTACT_EPS: f64 = 1e-9;
const PAD: f64 = 1e-5;

#[derive(Debug, Clone)]
pub struct AssemblyBody {
    pub name: String,
    pub part_type: String,
    pub mesh: TriMesh,
    pub pose: Transform3,
    pub bends: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ClashFinding {
    pub body_a: String,
    pub body_b: String,
    pub penetration_m: f64,
    pub contact_point: Vec3,
    pub suggested_move: Vec3,
    pub topo_a: TopoId,
    pub topo_b: TopoId,
}

#[must_use]
pub fn under(path: &str, name: &str) -> bool {
    if let Some(own) = name.strip_suffix('#') {
        return path == own || path.strip_prefix(name).is_some_and(|copy| !copy.contains('.'));
    }
    path.strip_prefix(name)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(['.', '#']))
}

pub(crate) fn meant(shared: &[Vec<String>], a: &str, b: &str) -> bool {
    let at = |group: &[String], path: &str| group.iter().position(|name| under(path, name));
    shared.iter().any(|group| {
        let pair = at(group, a).zip(at(group, b));
        pair.is_some_and(|(a, b)| a != b)
    })
}

impl ClashFinding {
    #[must_use]
    pub fn stated(&self, shared: &[Vec<String>]) -> bool {
        meant(shared, &self.body_a, &self.body_b)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct DuplicatePlacement {
    pub body_a: String,
    pub body_b: String,
    pub translation_delta_m: f64,
    pub rotation_delta_rad: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ClashReport {
    pub clashes: Vec<ClashFinding>,
    pub duplicates: Vec<DuplicatePlacement>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MotionStep {
    pub time_s: f64,
    pub label: String,
    pub angle_rad: f64,
    pub poses: Vec<(String, Transform3)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MotionClashFinding {
    pub step_index: usize,
    pub time_s: f64,
    pub angle_deg: f64,
    pub label: String,
    pub finding: ClashFinding,
}

pub(crate) fn transform_mesh(mesh: &TriMesh, pose: &Transform3) -> Result<TriMesh, MeshError> {
    mesh.validate_buffers()?;
    let mut out = TriMesh::default();
    out.xs.reserve(mesh.xs.len());
    out.ys.reserve(mesh.ys.len());
    out.zs.reserve(mesh.zs.len());
    for i in 0..mesh.xs.len() {
        let (Some(&x), Some(&y), Some(&z)) = (mesh.xs.get(i), mesh.ys.get(i), mesh.zs.get(i))
        else {
            return Err(MeshError::InvalidBufferLengths {
                vertices: mesh.xs.len(),
                indices: mesh.indices.len(),
                tags: mesh.topo_tags.len(),
            });
        };
        let p = pose.apply_point(Vec3::new(x, y, z));
        out.xs.push(p.x);
        out.ys.push(p.y);
        out.zs.push(p.z);
    }
    out.indices = mesh.indices.clone();
    out.topo_tags = mesh.topo_tags.clone();
    Ok(out)
}

fn rotation_delta_rad(a: &Transform3, b: &Transform3) -> f64 {
    let ra = a.rotation_rows();
    let rb = b.rotation_rows();
    let diff_sq = (ra[0] - rb[0]).norm_sq()
        + (ra[1] - rb[1]).norm_sq()
        + (ra[2] - rb[2]).norm_sq();
    let frob = diff_sq.sqrt();
    let s = (frob / (2.0 * SQRT_2)).clamp(0.0, 1.0);
    2.0 * s.asin()
}

fn projection_range(mesh: &TriMesh, axis: Vec3) -> Result<(f64, f64), MeshError> {
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for i in 0..mesh.xs.len() {
        let (Some(&x), Some(&y), Some(&z)) = (mesh.xs.get(i), mesh.ys.get(i), mesh.zs.get(i))
        else {
            return Err(MeshError::InvalidBufferLengths {
                vertices: mesh.xs.len(),
                indices: mesh.indices.len(),
                tags: mesh.topo_tags.len(),
            });
        };
        let proj = Vec3::new(x, y, z).dot(axis);
        if proj < lo {
            lo = proj;
        }
        if proj > hi {
            hi = proj;
        }
    }
    Ok((lo, hi))
}

fn compute_mtv(
    mesh_a: &TriMesh,
    mesh_b: &TriMesh,
    aabb_a: Aabb3,
    aabb_b: Aabb3,
    extra_axes: &[Vec3],
) -> Result<(f64, Vec3), MeshError> {
    let mut axes: Vec<Vec3> = Vec::with_capacity(7 + extra_axes.len());
    axes.push(Vec3::UNIT_X);
    axes.push(Vec3::UNIT_Y);
    axes.push(Vec3::UNIT_Z);
    if let Ok(dir) = (aabb_b.center() - aabb_a.center()).try_normalize() {
        axes.push(dir);
    }
    for &ax in extra_axes {
        if let Ok(u) = ax.try_normalize()
            && axes.iter().all(|prev| prev.dot(u).abs() < 0.999)
        {
            axes.push(u);
        }
    }
    let mut best_pen = f64::INFINITY;
    let mut best_move = Vec3::UNIT_X;
    for axis in axes {
        let (a_lo, a_hi) = projection_range(mesh_a, axis)?;
        let (b_lo, b_hi) = projection_range(mesh_b, axis)?;
        let shift_pos = a_hi - b_lo;
        let shift_neg = b_hi - a_lo;
        if shift_pos <= 0.0 || shift_neg <= 0.0 {
            continue;
        }
        if shift_pos <= shift_neg {
            if shift_pos < best_pen {
                best_pen = shift_pos;
                best_move = axis;
            }
        } else if shift_neg < best_pen {
            best_pen = shift_neg;
            best_move = -axis;
        }
    }
    if !best_pen.is_finite() {
        return Ok((0.0, Vec3::ZERO));
    }
    Ok((best_pen, best_move.scale(best_pen + PAD)))
}

struct NarrowHit {
    topo_a: TopoId,
    topo_b: TopoId,
    normals: Vec<Vec3>,
}

fn narrow_phase_moller(
    mesh_a: &TriMesh,
    bvh_a: &Lbvh,
    mesh_b: &TriMesh,
    bvh_b: &Lbvh,
    aabb_a: Aabb3,
    aabb_b: Aabb3,
) -> Result<Option<NarrowHit>, MeshError> {
    let clashes = bvh_a.find_mesh_clashes(mesh_a, bvh_b, mesh_b)?;
    let scale = aabb_a.union(aabb_b).extents().norm().max(1e-6);
    let tol = scale * 1e-9;
    let mut normals: Vec<Vec3> = Vec::new();
    let mut topo_pair: Option<(TopoId, TopoId)> = None;
    for c in clashes {
        let (tri_a, ta) = mesh_a.triangle(c.tri_a)?;
        let (tri_b, tb) = mesh_b.triangle(c.tri_b)?;
        if let Some(TriTriHit::Segment(p0, p1)) = moller_tri_tri(tri_a, tri_b, tol) {
            if p0.distance(p1) <= CONTACT_EPS {
                continue;
            }
            if topo_pair.is_none() {
                topo_pair = Some((ta, tb));
            }
            if normals.len() < 12 {
                if let Some(n) = triangle_unit_normal(tri_a) {
                    normals.push(n);
                }
                if let Some(n) = triangle_unit_normal(tri_b) {
                    normals.push(n);
                }
            }
        }
    }
    Ok(topo_pair.map(|(topo_a, topo_b)| NarrowHit {
        topo_a,
        topo_b,
        normals,
    }))
}

struct PreparedBody {
    world_mesh: TriMesh,
    bvh: Lbvh,
    aabb: Aabb3,
}

impl PreparedBody {
    fn solid(&self) -> Solid<'_> {
        Solid {
            mesh: &self.world_mesh,
            bvh: &self.bvh,
            aabb: self.aabb,
        }
    }
}

fn same_shape(one: &PreparedBody, two: &PreparedBody) -> bool {
    let (a, b) = (&one.world_mesh, &two.world_mesh);
    let near = |own: &[f64], other: &[f64]| {
        let mut pairs = own.iter().zip(other);
        own.len() == other.len() && pairs.all(|(p, q)| (p - q).abs() <= DUP_POS_TOL)
    };
    a.indices == b.indices && near(&a.xs, &b.xs) && near(&a.ys, &b.ys) && near(&a.zs, &b.zs)
}

fn meet(one: &PreparedBody, two: &PreparedBody, least: f64) -> Result<Option<ClashFinding>, MeshError> {
    let (a, b) = (&one.world_mesh, &two.world_mesh);
    let Some(hit) = narrow_phase_moller(a, &one.bvh, b, &two.bvh, one.aabb, two.aabb)? else {
        return Ok(None);
    };
    let Some((depth, spot)) = deepest(&one.solid(), &two.solid())?.filter(|(depth, _)| *depth + CONTACT_EPS >= least) else {
        return Ok(None);
    };
    let (way_out, suggested_move) = compute_mtv(a, b, one.aabb, two.aabb, &hit.normals)?;
    Ok(Some(ClashFinding {
        body_a: String::new(),
        body_b: String::new(),
        penetration_m: depth.min(way_out),
        contact_point: spot,
        suggested_move,
        topo_a: hit.topo_a,
        topo_b: hit.topo_b,
    }))
}

fn check_prepared(
    bodies: &[AssemblyBody],
    prepared: &[PreparedBody],
    clearance_tol_m: f64,
) -> Result<ClashReport, MeshError> {
    if bodies.len() < 2 {
        return Ok(ClashReport { clashes: Vec::new(), duplicates: Vec::new() });
    }
    let mut duplicates = Vec::new();
    for i in 0..bodies.len() {
        let Some(bi) = bodies.get(i) else {
            continue;
        };
        for j in (i + 1)..bodies.len() {
            let Some(bj) = bodies.get(j) else {
                continue;
            };
            if bi.part_type != bj.part_type {
                continue;
            }
            let t_delta = (bi.pose.translation() - bj.pose.translation()).norm();
            let r_delta = rotation_delta_rad(&bi.pose, &bj.pose);
            let twin = prepared
                .get(i)
                .zip(prepared.get(j))
                .is_some_and(|(one, two)| same_shape(one, two));
            if t_delta <= DUP_POS_TOL && r_delta <= DUP_ROT_TOL && twin {
                duplicates.push(DuplicatePlacement {
                    body_a: bi.name.clone(),
                    body_b: bj.name.clone(),
                    translation_delta_m: t_delta,
                    rotation_delta_rad: r_delta,
                });
            }
        }
    }
    let boxes: Vec<Aabb3> = prepared.iter().map(|p| p.aabb).collect();
    let broad = Lbvh::from_aabbs(&boxes)?;
    let pairs = broad.find_clashes();
    let least = clearance_tol_m.max(CLASH_M);
    let met = pairs.into_par_iter().map(|(i, j)| {
        let (Some(bi), Some(bj), Some(pi), Some(pj)) =
            (bodies.get(i), bodies.get(j), prepared.get(i), prepared.get(j))
        else {
            return Ok(None);
        };
        Ok(meet(pi, pj, least)?.map(|met| ClashFinding {
            body_a: bi.name.clone(),
            body_b: bj.name.clone(),
            ..met
        }))
    });
    let met: Vec<Option<ClashFinding>> = met.collect::<Result<_, MeshError>>()?;
    let clashes = met.into_iter().flatten().collect();
    Ok(ClashReport { clashes, duplicates })
}

pub fn check_assembly_clashes(
    bodies: &[AssemblyBody],
    clearance_tol_m: f64,
) -> Result<ClashReport, MeshError> {
    if !clearance_tol_m.is_finite() || clearance_tol_m < 0.0 {
        return Err(MeshError::InvalidTolerance {
            name: "clearance_tol_m",
            value: clearance_tol_m,
        });
    }
    let prepared = bodies.par_iter().map(|body| {
        let world_mesh = transform_mesh(&body.mesh, &body.pose)?;
        let aabb = world_mesh.aabb()?;
        let bvh = Lbvh::from_mesh(&world_mesh)?;
        Ok(PreparedBody { world_mesh, bvh, aabb })
    });
    let prepared: Vec<PreparedBody> = prepared.collect::<Result<_, MeshError>>()?;
    check_prepared(bodies, &prepared, clearance_tol_m)
}

pub fn check_motion_clashes(
    bodies: &[AssemblyBody],
    steps: &[MotionStep],
    clearance_tol_m: f64,
) -> Result<Vec<MotionClashFinding>, MeshError> {
    if !clearance_tol_m.is_finite() || clearance_tol_m < 0.0 {
        return Err(MeshError::InvalidTolerance {
            name: "clearance_tol_m",
            value: clearance_tol_m,
        });
    }
    let mut current_bodies = bodies.to_vec();
    let mut prepared = Vec::with_capacity(bodies.len());
    for body in &current_bodies {
        let world_mesh = transform_mesh(&body.mesh, &body.pose)?;
        let aabb = world_mesh.aabb()?;
        let bvh = Lbvh::from_mesh(&world_mesh)?;
        prepared.push(PreparedBody { world_mesh, bvh, aabb });
    }
    let mut out = Vec::new();
    for (step_index, step) in steps.iter().enumerate() {
        for (name, pose) in &step.poses {
            if let Some(pos) = current_bodies.iter().position(|b| &b.name == name)
                && let (Some(body), Some(slot)) =
                    (current_bodies.get_mut(pos), prepared.get_mut(pos))
                && body.pose != *pose
            {
                body.pose = *pose;
                let world_mesh = transform_mesh(&body.mesh, pose)?;
                let aabb = world_mesh.aabb()?;
                let bvh = Lbvh::from_mesh(&world_mesh)?;
                *slot = PreparedBody { world_mesh, bvh, aabb };
            }
        }
        let report = check_prepared(&current_bodies, &prepared, clearance_tol_m)?;
        let angle_deg = step.angle_rad.to_degrees();
        for finding in report.clashes {
            out.push(MotionClashFinding {
                step_index,
                time_s: step.time_s,
                angle_deg,
                label: step.label.clone(),
                finding,
            });
        }
    }
    Ok(out)
}
