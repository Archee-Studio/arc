use std::f64::consts::PI;

use crate::geom::{Aabb3, Vec3};

use crate::mesh::check::clash::{meant, transform_mesh, AssemblyBody};
use crate::mesh::check::depth::{Solid, CONTACT_M};
use crate::mesh::error::MeshError;
use crate::mesh::spatial::lbvh::Lbvh;
use crate::mesh::tri::mesh::TriMesh;
use crate::mesh::tri::tri_math::{triangle_area, triangle_centroid, triangle_unit_normal};

const DEFAULT_DIRECTIONS: usize = 64;
const FACE_DIRECTIONS: usize = 4;
const SAME_WAY: f64 = 0.9999;
const NEAR_CORNER: f64 = 0.02;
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

fn main_directions() -> Vec<Vec3> {
    let mut dirs = Vec::with_capacity(DEFAULT_DIRECTIONS + 6);
    for axis in [Vec3::UNIT_Z, Vec3::UNIT_X, Vec3::UNIT_Y] {
        dirs.extend([axis, -axis]);
    }
    dirs.extend(fibonacci_sphere_directions(DEFAULT_DIRECTIONS));
    dirs
}

fn face_directions(mesh: &TriMesh, known: &[Vec3]) -> Result<Vec<Vec3>, MeshError> {
    let mut faces: Vec<(Vec3, f64)> = Vec::new();
    for index in 0..mesh.triangle_count() {
        let (tri, _) = mesh.triangle(index)?;
        let Some(normal) = triangle_unit_normal(tri) else {
            continue;
        };
        let size = triangle_area(tri);
        match faces.iter_mut().find(|(way, _)| way.dot(normal) > SAME_WAY) {
            Some((_, area)) => *area += size,
            None => faces.push((normal, size)),
        }
    }
    faces.sort_by(|a, b| b.1.total_cmp(&a.1));
    let fresh = |way: &Vec3| known.iter().all(|dir| dir.dot(*way) <= SAME_WAY);
    let ways = faces.into_iter().map(|(way, _)| way).filter(fresh);
    Ok(ways.take(FACE_DIRECTIONS).collect())
}

fn next_hit(
    from: Vec3,
    dir: Vec3,
    target: &OrderBody,
    left: f64,
) -> Result<Option<(f64, bool)>, MeshError> {
    let mut gone = 0.0;
    while gone < left {
        let start = from + dir.scale(gone);
        let Some(hit) = target
            .bvh
            .raycast(&target.world_mesh, start, dir, left - gone)?
        else {
            return Ok(None);
        };
        let (tri, _) = target.world_mesh.triangle(hit.triangle_index)?;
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
    target: &OrderBody,
    sweep_len: f64,
) -> Result<bool, MeshError> {
    let solid = Solid {
        mesh: &target.world_mesh,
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
            if solid.depth(middle)? > CONTACT_M {
                return Ok(true);
            }
        }
        gone = at + MIN_HIT_T;
        if gone >= sweep_len {
            break;
        }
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
    shared: &[Vec<String>],
) -> Result<Option<Vec3>, MeshError> {
    let Some(mover) = items.get(idx) else {
        return Ok(None);
    };
    let own = face_directions(&mover.world_mesh, dirs)?;
    for &dir in dirs.iter().chain(&own) {
        let mut is_blocked = false;
        for (j, other) in items.iter().enumerate() {
            if j == idx || other.removed || other.bends || meant(shared, &mover.name, &other.name) {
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
            "checked {checked} of {total} bodies with {dirs_count} directions and their own faces; {skipped} skipped due to max_bodies limit; {blocked} blocked"
        )
    } else {
        format!(
            "checked all {checked} bodies with {dirs_count} directions and their own faces; 0 skipped; {blocked} blocked"
        )
    }
}

pub fn solve_assembly_order(
    bodies: &[AssemblyBody],
    max_bodies: Option<usize>,
    shared: &[Vec<String>],
) -> Result<AssemblyOrderReport, MeshError> {
    let total = bodies.len();
    let checked = match max_bodies {
        Some(limit) => limit.min(total),
        None => total,
    };
    let skipped = total.saturating_sub(checked);
    let dirs = main_directions();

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
        let solid = Solid {
            mesh: &world_mesh,
            bvh: &bvh,
            aabb,
        };
        let samples = collect_samples(&solid, 64)?;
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
            let free = find_free_direction(i, &items, &dirs, sweep_len, shared)?;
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
