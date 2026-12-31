use arc_kernel::geom::{Aabb3, Vec3};
use arc_kernel::mesh::TriMesh;

use crate::cam::error::CamError;
use crate::cam::toolpath::{
    COORD_EPS, ContourSliceSpec, MAX_PLAN_STEPS, Move, Operation, PocketSpec, build_z_levels,
};

pub fn slice_mesh_profile_xy(mesh: &TriMesh, z_level: f64) -> Result<Aabb3, CamError> {
    mesh.validate_buffers()?;
    if !z_level.is_finite() {
        return Err(CamError::EmptySlice { z_level });
    }
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    let mut hit_count = 0usize;

    for ti in 0..mesh.indices.len() {
        let ([a, b, c], _topo) = mesh.triangle(ti)?;
        for (p0, p1) in [(a, b), (b, c), (c, a)] {
            if let Some(pt) = intersect_segment_z(p0, p1, z_level) {
                min_x = min_x.min(pt.x);
                min_y = min_y.min(pt.y);
                max_x = max_x.max(pt.x);
                max_y = max_y.max(pt.y);
                hit_count = hit_count.saturating_add(1);
            }
        }
    }

    if hit_count == 0 || !min_x.is_finite() || !min_y.is_finite() {
        return Err(CamError::EmptySlice { z_level });
    }
    Ok(Aabb3::try_new(Vec3::new(min_x, min_y, z_level), Vec3::new(max_x, max_y, z_level))?)
}

fn intersect_segment_z(p0: Vec3, p1: Vec3, z_level: f64) -> Option<Vec3> {
    let d0 = p0.z - z_level;
    let d1 = p1.z - z_level;
    if d0.abs() <= COORD_EPS {
        return Some(Vec3::new(p0.x, p0.y, z_level));
    }
    if d1.abs() <= COORD_EPS {
        return Some(Vec3::new(p1.x, p1.y, z_level));
    }
    if (d0 < 0.0 && d1 < 0.0) || (d0 > 0.0 && d1 > 0.0) {
        return None;
    }
    let denom = p1.z - p0.z;
    if denom.abs() <= COORD_EPS {
        return None;
    }
    let t = (z_level - p0.z) / denom;
    Some(Vec3::new(p0.x + t * (p1.x - p0.x), p0.y + t * (p1.y - p0.y), z_level))
}

pub fn plan_z_level_contour(
    name: impl Into<String>,
    mesh: &TriMesh,
    spec: ContourSliceSpec,
) -> Result<Operation, CamError> {
    let op_name = name.into();
    let mesh_bounds = mesh.aabb()?;
    if !spec.safe_z.is_finite() || spec.safe_z <= mesh_bounds.max.z {
        return Err(CamError::ClearanceViolation {
            operation: op_name,
            safe_z: spec.safe_z,
            stock_top_z: mesh_bounds.max.z,
        });
    }
    if spec.stepdown_mm > spec.tool.flute_length_mm {
        return Err(CamError::InvalidOperation {
            name: op_name,
            reason: "stepdown_mm exceeds tool flute length",
        });
    }
    if !spec.stock_offset_mm.is_finite() || spec.stock_offset_mm < 0.0 {
        return Err(CamError::InvalidOperation {
            name: op_name,
            reason: "stock_offset_mm must be finite and >= 0",
        });
    }
    if !spec.corner_radius_mm.is_finite() || spec.corner_radius_mm < 0.0 {
        return Err(CamError::InvalidOperation {
            name: op_name,
            reason: "corner_radius_mm must be finite and >= 0",
        });
    }

    let z_levels = build_z_levels(spec.z_top, spec.z_bottom, spec.stepdown_mm, &op_name)?;
    let offset = spec.tool.radius_mm() + spec.stock_offset_mm;
    let mut moves = Vec::new();

    for z in z_levels {
        let profile = slice_mesh_profile_xy(mesh, z)?;
        let x0 = profile.min.x - offset;
        let x1 = profile.max.x + offset;
        let y0 = profile.min.y - offset;
        let y1 = profile.max.y + offset;
        let r = spec.corner_radius_mm.min(offset).min(0.49 * (x1 - x0)).min(0.49 * (y1 - y0));

        moves.push(Move::Rapid { to: Vec3::new(x0 + r, y0, spec.safe_z) });
        moves.push(Move::Linear {
            to: Vec3::new(x0 + r, y0, z),
            feed_mm_min: spec.params.plunge_feed_mm_min,
        });
        if r > COORD_EPS {
            moves.push(Move::Linear { to: Vec3::new(x1 - r, y0, z), feed_mm_min: spec.params.feed_mm_min });
            moves.push(Move::ArcCcw {
                to: Vec3::new(x1, y0 + r, z),
                center_offset_xy: [0.0, r],
                feed_mm_min: spec.params.feed_mm_min,
            });
            moves.push(Move::Linear { to: Vec3::new(x1, y1 - r, z), feed_mm_min: spec.params.feed_mm_min });
            moves.push(Move::ArcCcw {
                to: Vec3::new(x1 - r, y1, z),
                center_offset_xy: [-r, 0.0],
                feed_mm_min: spec.params.feed_mm_min,
            });
            moves.push(Move::Linear { to: Vec3::new(x0 + r, y1, z), feed_mm_min: spec.params.feed_mm_min });
            moves.push(Move::ArcCcw {
                to: Vec3::new(x0, y1 - r, z),
                center_offset_xy: [0.0, -r],
                feed_mm_min: spec.params.feed_mm_min,
            });
            moves.push(Move::Linear { to: Vec3::new(x0, y0 + r, z), feed_mm_min: spec.params.feed_mm_min });
            moves.push(Move::ArcCcw {
                to: Vec3::new(x0 + r, y0, z),
                center_offset_xy: [r, 0.0],
                feed_mm_min: spec.params.feed_mm_min,
            });
            moves.push(Move::Rapid { to: Vec3::new(x0 + r, y0, spec.safe_z) });
        } else {
            moves.push(Move::Linear { to: Vec3::new(x1, y0, z), feed_mm_min: spec.params.feed_mm_min });
            moves.push(Move::Linear { to: Vec3::new(x1, y1, z), feed_mm_min: spec.params.feed_mm_min });
            moves.push(Move::Linear { to: Vec3::new(x0, y1, z), feed_mm_min: spec.params.feed_mm_min });
            moves.push(Move::Linear { to: Vec3::new(x0, y0, z), feed_mm_min: spec.params.feed_mm_min });
            moves.push(Move::Rapid { to: Vec3::new(x0, y0, spec.safe_z) });
        }
    }

    Ok(Operation {
        name: op_name,
        tool_number: spec.tool.number,
        spindle_rpm: spec.params.spindle_rpm,
        safe_z: spec.safe_z,
        moves,
    })
}

pub fn plan_rectangular_pocket(name: impl Into<String>, spec: PocketSpec) -> Result<Operation, CamError> {
    let op_name = name.into();
    if !spec.safe_z.is_finite() || spec.safe_z <= spec.z_top {
        return Err(CamError::ClearanceViolation {
            operation: op_name,
            safe_z: spec.safe_z,
            stock_top_z: spec.z_top,
        });
    }
    if !spec.stepover_mm.is_finite()
        || spec.stepover_mm <= 0.0
        || spec.stepover_mm > spec.tool.diameter_mm
    {
        return Err(CamError::InvalidOperation {
            name: op_name,
            reason: "stepover_mm must be in (0, tool.diameter_mm]",
        });
    }
    if spec.stepdown_mm > spec.tool.flute_length_mm {
        return Err(CamError::InvalidOperation {
            name: op_name,
            reason: "stepdown_mm exceeds tool flute length",
        });
    }
    let tool_r = spec.tool.radius_mm();
    let ix0 = spec.bounds.min.x + tool_r;
    let ix1 = spec.bounds.max.x - tool_r;
    let iy0 = spec.bounds.min.y + tool_r;
    let iy1 = spec.bounds.max.y - tool_r;
    if !ix0.is_finite()
        || !ix1.is_finite()
        || !iy0.is_finite()
        || !iy1.is_finite()
        || ix1 < ix0
        || iy1 < iy0
    {
        return Err(CamError::InvalidOperation {
            name: op_name,
            reason: "pocket is narrower than tool diameter",
        });
    }

    let z_levels = build_z_levels(spec.z_top, spec.z_bottom, spec.stepdown_mm, &op_name)?;
    let cx = 0.5 * (ix0 + ix1);
    let cy = 0.5 * (iy0 + iy1);
    let half_x = 0.5 * (ix1 - ix0);
    let half_y = 0.5 * (iy1 - iy0);
    let max_half = half_x.min(half_y);
    let helix_r = (0.4 * spec.tool.diameter_mm).min(max_half * 0.5);

    let max_ramp_deg = 3.0_f64;
    let mut prev_z = spec.z_top;
    let mut moves = Vec::new();
    for z in z_levels {
        moves.push(Move::Rapid { to: Vec3::new(cx + helix_r, cy, spec.safe_z) });
        if helix_r > COORD_EPS {
            let circ = core::f64::consts::TAU * helix_r;
            let max_dz_per_turn = (circ * max_ramp_deg.to_radians().tan()).max(0.25);
            let dz_total = (prev_z - z).max(0.0);
            let turns_raw = (dz_total / max_dz_per_turn).ceil().clamp(1.0, 20.0);
            let mut cur_z = prev_z;
            let mut remaining = turns_raw;
            while remaining > 0.5 {
                let step = (cur_z - z) / remaining;
                cur_z -= step;
                moves.push(Move::ArcCcw {
                    to: Vec3::new(cx + helix_r, cy, cur_z),
                    center_offset_xy: [-helix_r, 0.0],
                    feed_mm_min: spec.params.plunge_feed_mm_min,
                });
                remaining -= 1.0;
            }
        } else {
            moves.push(Move::Linear {
                to: Vec3::new(cx, cy, z),
                feed_mm_min: spec.params.plunge_feed_mm_min,
            });
        }
        prev_z = z;

        let mut ring_inset = max_half;
        let mut ring_count = 0usize;
        while ring_inset > COORD_EPS {
            if ring_count >= MAX_PLAN_STEPS {
                return Err(CamError::TooManySteps { count: ring_count, limit: MAX_PLAN_STEPS });
            }
            ring_inset = (ring_inset - spec.stepover_mm).max(0.0);
            let rx0 = ix0 + ring_inset;
            let rx1 = ix1 - ring_inset;
            let ry0 = iy0 + ring_inset;
            let ry1 = iy1 - ring_inset;
            moves.push(Move::Linear { to: Vec3::new(rx0, ry0, z), feed_mm_min: spec.params.feed_mm_min });
            moves.push(Move::Linear { to: Vec3::new(rx1, ry0, z), feed_mm_min: spec.params.feed_mm_min });
            moves.push(Move::Linear { to: Vec3::new(rx1, ry1, z), feed_mm_min: spec.params.feed_mm_min });
            moves.push(Move::Linear { to: Vec3::new(rx0, ry1, z), feed_mm_min: spec.params.feed_mm_min });
            moves.push(Move::Linear { to: Vec3::new(rx0, ry0, z), feed_mm_min: spec.params.feed_mm_min });
            ring_count = ring_count.saturating_add(1);
        }
        moves.push(Move::Linear {
            to: Vec3::new(ix0, iy0, (z + 0.5).min(spec.safe_z)),
            feed_mm_min: spec.params.feed_mm_min,
        });
        moves.push(Move::Rapid { to: Vec3::new(ix0, iy0, spec.safe_z) });
    }

    Ok(Operation {
        name: op_name,
        tool_number: spec.tool.number,
        spindle_rpm: spec.params.spindle_rpm,
        safe_z: spec.safe_z,
        moves,
    })
}
