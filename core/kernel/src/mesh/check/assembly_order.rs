use std::f64::consts::PI;

use crate::geom::{Aabb3, Vec3};

use crate::mesh::check::clash::{transform_mesh, AssemblyBody};
use crate::mesh::error::MeshError;
use crate::mesh::spatial::lbvh::Lbvh;
use crate::mesh::tri::mesh::TriMesh;
use crate::mesh::tri::tri_math::{triangle_centroid, triangle_unit_normal};

const DEFAULT_DIRECTIONS: usize = 64;
const GRAZE_DOT_EPS: f64 = 1e-4;
const MIN_HIT_T: f64 = 1e-5;

#[derive(Debug, Clone, PartialEq)]
pub struct ExtractionStep {
    pub step: usize,
    pub name: String,
    pub part_type: String,
    pub direction: Vec3,
    pub flexible: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AssemblyOrderReport {
    pub order: Vec<ExtractionStep>,
    pub blocked: Vec<String>,
    pub checked_bodies: usize,
    pub skipped_bodies: usize,
    pub complete: bool,
    pub disclosure: String,
}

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

struct OrderBody {
    name: String,
    part_type: String,
    bends: bool,
    world_mesh: TriMesh,
    bvh: Lbvh,
    aabb: Aabb3,
    samples: Vec<Vec3>,
    removed: bool,
}

fn collect_samples(mesh: &TriMesh, max_samples: usize) -> Result<Vec<Vec3>, MeshError> {
    let tri_count = mesh.triangle_count();
    let stride = (tri_count / max_samples.max(1)).max(1);
    let mut out = Vec::with_capacity(max_samples.min(tri_count + mesh.vertex_count()));
    let mut ti = 0_usize;
    while ti < tri_count {
        let (tri, _) = mesh.triangle(ti)?;
        out.push(triangle_centroid(tri));
        ti += stride;
    }
    let v_count = mesh.xs.len();
    let v_stride = (v_count / max_samples.max(1)).max(1);
    let mut vi = 0_usize;
    while vi < v_count {
        let Ok(v_u32) = u32::try_from(vi) else {
            break;
        };
        out.push(mesh.vertex(v_u32)?);
        vi += v_stride;
    }
    Ok(out)
}

fn ray_blocked(
    origin: Vec3,
    dir: Vec3,
    target: &OrderBody,
    sweep_len: f64,
) -> Result<bool, MeshError> {
    let mut cur = origin;
    let mut remaining = sweep_len;
    let mut guard = 0_usize;
    while guard < 16 {
        guard += 1;
        let Some(hit) = target.bvh.raycast(&target.world_mesh, cur, dir, remaining)? else {
            return Ok(false);
        };
        let (tri, _) = target.world_mesh.triangle(hit.triangle_index)?;
        let Some(normal) = triangle_unit_normal(tri) else {
            return Ok(false);
        };
        let is_grazing = normal.dot(dir).abs() <= GRAZE_DOT_EPS;
        if hit.distance > MIN_HIT_T && !is_grazing {
            return Ok(true);
        }
        let step = hit.distance + MIN_HIT_T;
        if step >= remaining {
            return Ok(false);
        }
        cur = cur + dir.scale(step);
        remaining -= step;
    }
    Ok(false)
}

fn body_blocked_by(
    mover: &OrderBody,
    blocker: &OrderBody,
    dir: Vec3,
    sweep_len: f64,
) -> Result<bool, MeshError> {
    let delta = dir.scale(sweep_len);
    let moved_aabb = Aabb3::try_new(mover.aabb.min + delta, mover.aabb.max + delta)?;
    let swept_aabb = mover.aabb.union(moved_aabb);
    if !swept_aabb.intersects(blocker.aabb) {
        return Ok(false);
    }
    for &p in &mover.samples {
        if ray_blocked(p, dir, blocker, sweep_len)? {
            return Ok(true);
        }
    }
    let rev = -dir;
    for &q in &blocker.samples {
        if ray_blocked(q, rev, mover, sweep_len)? {
            return Ok(true);
        }
    }
    Ok(false)
}

fn find_free_direction(
    idx: usize,
    items: &[OrderBody],
    dirs: &[Vec3],
    sweep_len: f64,
) -> Result<Option<Vec3>, MeshError> {
    let Some(mover) = items.get(idx) else {
        return Ok(None);
    };
    for &dir in dirs {
        let mut is_blocked = false;
        for (j, other) in items.iter().enumerate() {
            if j == idx || other.removed || other.bends {
                continue;
            }
            if body_blocked_by(mover, other, dir, sweep_len)? {
                is_blocked = true;
                break;
            }
        }
        if !is_blocked {
            return Ok(Some(dir));
        }
    }
    Ok(None)
}

fn build_disclosure(
    total: usize,
    checked: usize,
    skipped: usize,
    blocked: usize,
    dirs_count: usize,
) -> String {
    if skipped > 0 {
        format!(
            "checked {checked} of {total} bodies with {dirs_count} directions; {skipped} skipped due to max_bodies limit; {blocked} blocked"
        )
    } else {
        format!(
            "checked all {checked} bodies with {dirs_count} directions; 0 skipped; {blocked} blocked"
        )
    }
}

pub fn solve_assembly_order(
    bodies: &[AssemblyBody],
    max_bodies: Option<usize>,
) -> Result<AssemblyOrderReport, MeshError> {
    let total = bodies.len();
    let checked = match max_bodies {
        Some(limit) => limit.min(total),
        None => total,
    };
    let skipped = total.saturating_sub(checked);
    let dirs = fibonacci_sphere_directions(DEFAULT_DIRECTIONS);

    if checked == 0 {
        return Ok(AssemblyOrderReport {
            order: Vec::new(),
            blocked: Vec::new(),
            checked_bodies: 0,
            skipped_bodies: skipped,
            complete: skipped == 0,
            disclosure: build_disclosure(total, 0, skipped, 0, dirs.len()),
        });
    }

    let mut items = Vec::with_capacity(checked);
    for body in bodies.iter().take(checked) {
        let world_mesh = transform_mesh(&body.mesh, &body.pose)?;
        let aabb = world_mesh.aabb()?;
        let bvh = Lbvh::from_mesh(&world_mesh)?;
        let samples = collect_samples(&world_mesh, 64)?;
        items.push(OrderBody {
            name: body.name.clone(),
            part_type: body.part_type.clone(),
            bends: body.bends,
            world_mesh,
            bvh,
            aabb,
            samples,
            removed: false,
        });
    }

    let mut scene = items.first().map_or(
        Aabb3::try_new(Vec3::ZERO, Vec3::ZERO),
        |it| Ok(it.aabb),
    )?;
    for it in items.iter().skip(1) {
        scene = scene.union(it.aabb);
    }
    let sweep_len = scene.extents().norm().max(1e-3) * 1.5;

    let mut order = Vec::with_capacity(checked);
    loop {
        let mut removed_any = false;
        for i in 0..items.len() {
            let Some(item) = items.get(i) else {
                continue;
            };
            if item.removed {
                continue;
            }
            let free = find_free_direction(i, &items, &dirs, sweep_len)?;
            let picked = if item.bends {
                free.or_else(|| dirs.first().copied())
            } else {
                free
            };
            if let Some(dir) = picked
                && let Some(slot) = items.get_mut(i)
            {
                slot.removed = true;
                order.push(ExtractionStep {
                    step: order.len(),
                    name: slot.name.clone(),
                    part_type: slot.part_type.clone(),
                    direction: dir,
                    flexible: slot.bends,
                });
                removed_any = true;
            }
        }
        if !removed_any {
            break;
        }
    }

    let blocked: Vec<String> = items
        .iter()
        .filter(|it| !it.removed)
        .map(|it| it.name.clone())
        .collect();
    let complete = blocked.is_empty() && skipped == 0;
    let disclosure = build_disclosure(total, checked, skipped, blocked.len(), dirs.len());
    Ok(AssemblyOrderReport {
        order,
        blocked,
        checked_bodies: checked,
        skipped_bodies: skipped,
        complete,
        disclosure,
    })
}
