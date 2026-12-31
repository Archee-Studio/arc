use std::collections::BTreeMap;

use arc_kernel::geom::Vec3;
use arc_kernel::mesh::{Lbvh, TriMesh};

use crate::cam::error::CamError;
use crate::cam::model::{StockBox, Tool};
use crate::cam::toolpath::{Move, Toolpath};

const SEG_EPS: f64 = 1e-9;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CheckOptions {
    pub clearance_mm: f64,
    pub flute_margin_mm: f64,
    pub sample_step_mm: f64,
    pub arc_tolerance_mm: f64,
    pub check_cut_gouge: bool,
}

impl Default for CheckOptions {
    fn default() -> Self {
        Self {
            clearance_mm: 0.05,
            flute_margin_mm: 0.01,
            sample_step_mm: 5.0,
            arc_tolerance_mm: 0.01,
            check_cut_gouge: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CheckReport {
    pub checked_moves: usize,
    pub rapid_moves_checked: usize,
    pub cut_moves_checked: usize,
    pub min_rapid_clearance_mm: f64,
    pub max_cut_depth_mm: f64,
}

struct CheckCtx<'a> {
    part_mesh: &'a TriMesh,
    bvh: &'a Lbvh,
    options: CheckOptions,
    tool_radius: f64,
    op_name: &'a str,
}

pub fn check_toolpath(
    toolpath: &Toolpath,
    tools: &[Tool],
    part_mesh: &TriMesh,
    bvh: &Lbvh,
    stock: &StockBox,
    options: CheckOptions,
) -> Result<CheckReport, CamError> {
    if toolpath.operations.is_empty() {
        return Err(CamError::EmptyToolpath);
    }
    if !options.clearance_mm.is_finite()
        || options.clearance_mm < 0.0
        || !options.flute_margin_mm.is_finite()
        || options.flute_margin_mm < 0.0
        || !options.sample_step_mm.is_finite()
        || options.sample_step_mm <= 0.0
        || !options.arc_tolerance_mm.is_finite()
        || options.arc_tolerance_mm <= 0.0
    {
        return Err(CamError::InvalidToolpath {
            reason: "verify options must be finite and within valid bounds",
        });
    }
    let mut tool_map = BTreeMap::new();
    for tool in tools {
        let _prev = tool_map.insert(tool.number, *tool);
    }

    let mut checked_moves = 0usize;
    let mut rapid_moves_checked = 0usize;
    let mut cut_moves_checked = 0usize;
    let mut min_rapid_clearance_mm = f64::INFINITY;
    let mut max_cut_depth_mm = 0.0_f64;

    let stock_top_z = stock.stock_top_z();
    let part_top_z = stock.part_top_z();

    for op in &toolpath.operations {
        let Some(tool) = tool_map.get(&op.tool_number).copied() else {
            return Err(CamError::UnknownTool {
                operation: op.name.clone(),
                tool_number: op.tool_number,
            });
        };
        if !op.safe_z.is_finite() || op.safe_z <= stock_top_z {
            return Err(CamError::ClearanceViolation {
                operation: op.name.clone(),
                safe_z: op.safe_z,
                stock_top_z,
            });
        }
        if !op.spindle_rpm.is_finite() || op.spindle_rpm <= 0.0 {
            return Err(CamError::InvalidCuttingParams {
                field: "spindle_rpm",
                reason: "must be finite and > 0",
            });
        }

        let ctx = CheckCtx {
            part_mesh,
            bvh,
            options,
            tool_radius: tool.radius_mm(),
            op_name: &op.name,
        };

        let mut cur: Option<Vec3> = None;
        for (move_idx, mv) in op.moves.iter().copied().enumerate() {
            checked_moves = checked_moves.saturating_add(1);
            match mv {
                Move::Rapid { to } => {
                    ensure_finite_vec(to, &op.name)?;
                    let start = cur.unwrap_or_else(|| Vec3::new(to.x, to.y, op.safe_z));
                    let clr = check_rapid_segment(&ctx, start, to, move_idx)?;
                    min_rapid_clearance_mm = min_rapid_clearance_mm.min(clr);
                    rapid_moves_checked = rapid_moves_checked.saturating_add(1);
                    cur = Some(to);
                }
                Move::Linear { to, feed_mm_min } => {
                    ensure_finite_vec(to, &op.name)?;
                    ensure_positive_feed(feed_mm_min, &op.name)?;
                    let start = cur.unwrap_or_else(|| Vec3::new(to.x, to.y, op.safe_z));
                    let depth = (part_top_z - to.z).max(0.0);
                    let engage = (stock_top_z - to.z).max(0.0);
                    check_flute_depth(depth, tool.flute_length_mm, options.flute_margin_mm, &op.name, move_idx)?;
                    max_cut_depth_mm = max_cut_depth_mm.max(engage);
                    if options.check_cut_gouge {
                        check_cut_segment_gouge(&ctx, start, to, move_idx)?;
                    }
                    cut_moves_checked = cut_moves_checked.saturating_add(1);
                    cur = Some(to);
                }
                Move::ArcCw { to, center_offset_xy, feed_mm_min }
                | Move::ArcCcw { to, center_offset_xy, feed_mm_min } => {
                    ensure_finite_vec(to, &op.name)?;
                    ensure_positive_feed(feed_mm_min, &op.name)?;
                    let start = cur.unwrap_or_else(|| Vec3::new(to.x, to.y, op.safe_z));
                    validate_arc(start, to, center_offset_xy, options.arc_tolerance_mm, &op.name)?;
                    let depth = (part_top_z - to.z).max(0.0);
                    let engage = (stock_top_z - to.z).max(0.0);
                    check_flute_depth(depth, tool.flute_length_mm, options.flute_margin_mm, &op.name, move_idx)?;
                    max_cut_depth_mm = max_cut_depth_mm.max(engage);
                    if options.check_cut_gouge {
                        let cw = matches!(mv, Move::ArcCw { .. });
                        check_cut_arc_gouge(&ctx, start, to, center_offset_xy, cw, move_idx)?;
                    }
                    cut_moves_checked = cut_moves_checked.saturating_add(1);
                    cur = Some(to);
                }
                Move::Drill { xy, r_plane_z, depth_z, peck_depth_mm, feed_mm_min } => {
                    if !xy[0].is_finite()
                        || !xy[1].is_finite()
                        || !r_plane_z.is_finite()
                        || !depth_z.is_finite()
                    {
                        return Err(CamError::InvalidOperation {
                            name: op.name.clone(),
                            reason: "non-finite drill coordinate",
                        });
                    }
                    ensure_positive_feed(feed_mm_min, &op.name)?;
                    if depth_z >= r_plane_z || r_plane_z >= op.safe_z {
                        return Err(CamError::InvalidOperation {
                            name: op.name.clone(),
                            reason: "drill must satisfy depth_z < r_plane_z < safe_z",
                        });
                    }
                    if let Some(q) = peck_depth_mm
                        && (!q.is_finite() || q <= 0.0)
                    {
                        return Err(CamError::InvalidOperation {
                            name: op.name.clone(),
                            reason: "drill peck depth must be finite and > 0",
                        });
                    }
                    let hole_depth = r_plane_z - depth_z;
                    check_flute_depth(hole_depth, tool.flute_length_mm, options.flute_margin_mm, &op.name, move_idx)?;
                    let rapid_top = Vec3::new(xy[0], xy[1], op.safe_z);
                    let rapid_r = Vec3::new(xy[0], xy[1], r_plane_z);
                    let start = cur.unwrap_or(rapid_top);
                    let clr_a = check_rapid_segment(&ctx, start, rapid_top, move_idx)?;
                    let clr_b = check_rapid_segment(&ctx, rapid_top, rapid_r, move_idx)?;
                    min_rapid_clearance_mm = min_rapid_clearance_mm.min(clr_a).min(clr_b);
                    max_cut_depth_mm = max_cut_depth_mm.max(hole_depth);
                    rapid_moves_checked = rapid_moves_checked.saturating_add(1);
                    cut_moves_checked = cut_moves_checked.saturating_add(1);
                    cur = Some(rapid_top);
                }
                Move::Tap { xy, r_plane_z, depth_z, pitch_mm, spindle_rpm, feed_mm_min } => {
                    if !xy[0].is_finite()
                        || !xy[1].is_finite()
                        || !r_plane_z.is_finite()
                        || !depth_z.is_finite()
                        || !pitch_mm.is_finite()
                        || pitch_mm <= 0.0
                        || !spindle_rpm.is_finite()
                        || spindle_rpm <= 0.0
                    {
                        return Err(CamError::InvalidOperation {
                            name: op.name.clone(),
                            reason: "invalid tap cycle parameters",
                        });
                    }
                    ensure_positive_feed(feed_mm_min, &op.name)?;
                    if depth_z >= r_plane_z || r_plane_z >= op.safe_z {
                        return Err(CamError::InvalidOperation {
                            name: op.name.clone(),
                            reason: "tap must satisfy depth_z < r_plane_z < safe_z",
                        });
                    }
                    let hole_depth = r_plane_z - depth_z;
                    check_flute_depth(hole_depth, tool.flute_length_mm, options.flute_margin_mm, &op.name, move_idx)?;
                    let rapid_top = Vec3::new(xy[0], xy[1], op.safe_z);
                    let rapid_r = Vec3::new(xy[0], xy[1], r_plane_z);
                    let start = cur.unwrap_or(rapid_top);
                    let clr_a = check_rapid_segment(&ctx, start, rapid_top, move_idx)?;
                    let clr_b = check_rapid_segment(&ctx, rapid_top, rapid_r, move_idx)?;
                    min_rapid_clearance_mm = min_rapid_clearance_mm.min(clr_a).min(clr_b);
                    max_cut_depth_mm = max_cut_depth_mm.max(hole_depth);
                    rapid_moves_checked = rapid_moves_checked.saturating_add(1);
                    cut_moves_checked = cut_moves_checked.saturating_add(1);
                    cur = Some(rapid_top);
                }
            }
        }
    }

    let final_clr = if min_rapid_clearance_mm.is_finite() { min_rapid_clearance_mm } else { 0.0 };
    Ok(CheckReport {
        checked_moves,
        rapid_moves_checked,
        cut_moves_checked,
        min_rapid_clearance_mm: final_clr,
        max_cut_depth_mm,
    })
}

fn ensure_finite_vec(p: Vec3, op_name: &str) -> Result<(), CamError> {
    if !p.is_finite() {
        return Err(CamError::InvalidOperation {
            name: op_name.to_owned(),
            reason: "non-finite target coordinate",
        });
    }
    Ok(())
}

fn ensure_positive_feed(feed: f64, op_name: &str) -> Result<(), CamError> {
    if !feed.is_finite() || feed <= 0.0 {
        return Err(CamError::InvalidOperation {
            name: op_name.to_owned(),
            reason: "feedrate must be finite and > 0",
        });
    }
    Ok(())
}

fn check_flute_depth(
    depth_mm: f64,
    flute_length_mm: f64,
    margin_mm: f64,
    op_name: &str,
    move_index: usize,
) -> Result<(), CamError> {
    if depth_mm > flute_length_mm + margin_mm {
        return Err(CamError::FluteDepthExceeded {
            operation: op_name.to_owned(),
            move_index,
            depth_mm,
            flute_length_mm,
        });
    }
    Ok(())
}

fn validate_arc(
    start: Vec3,
    end: Vec3,
    center_offset_xy: [f64; 2],
    tol_mm: f64,
    op_name: &str,
) -> Result<(), CamError> {
    let i = center_offset_xy[0];
    let j = center_offset_xy[1];
    if !i.is_finite() || !j.is_finite() {
        return Err(CamError::InvalidArc {
            operation: op_name.to_owned(),
            reason: "center offset must be finite",
        });
    }
    let r_start = i.hypot(j);
    let cx = start.x + i;
    let cy = start.y + j;
    let r_end = (end.x - cx).hypot(end.y - cy);
    if !r_start.is_finite() || !r_end.is_finite() || r_start <= SEG_EPS {
        return Err(CamError::InvalidArc {
            operation: op_name.to_owned(),
            reason: "arc radius must be finite and > 0",
        });
    }
    if (r_start - r_end).abs() > tol_mm {
        return Err(CamError::InvalidArc {
            operation: op_name.to_owned(),
            reason: "arc start and end radii mismatch",
        });
    }
    Ok(())
}

fn check_rapid_segment(
    ctx: &CheckCtx<'_>,
    start: Vec3,
    end: Vec3,
    move_index: usize,
) -> Result<f64, CamError> {
    let delta = end - start;
    let len = delta.norm();
    let mut min_dist = ctx.bvh.min_distance_to_point(ctx.part_mesh, end)?.distance;
    if min_dist <= ctx.options.clearance_mm {
        return Err(CamError::RapidCollision {
            operation: ctx.op_name.to_owned(),
            move_index,
            distance_mm: min_dist,
        });
    }
    if len <= SEG_EPS {
        return Ok(min_dist);
    }

    let dir = delta.scale(1.0 / len);
    let r = ctx.tool_radius;
    let offsets = [
        Vec3::ZERO,
        Vec3::new(r, 0.0, 0.0),
        Vec3::new(-r, 0.0, 0.0),
        Vec3::new(0.0, r, 0.0),
        Vec3::new(0.0, -r, 0.0),
    ];
    for off in offsets {
        if let Some(hit) = ctx.bvh.raycast(ctx.part_mesh, start + off, dir, len)? {
            return Err(CamError::RapidCollision {
                operation: ctx.op_name.to_owned(),
                move_index,
                distance_mm: hit.distance,
            });
        }
    }

    let step = ctx.options.sample_step_mm.max(0.5);
    let mut d = 0.0_f64;
    while d < len {
        let p = start + dir.scale(d);
        let dist = ctx.bvh.min_distance_to_point(ctx.part_mesh, p)?.distance;
        min_dist = min_dist.min(dist);
        if dist <= ctx.options.clearance_mm {
            return Err(CamError::RapidCollision {
                operation: ctx.op_name.to_owned(),
                move_index,
                distance_mm: dist,
            });
        }
        d += step;
    }
    Ok(min_dist)
}

fn check_point_gouge(ctx: &CheckCtx<'_>, p: Vec3, move_index: usize) -> Result<(), CamError> {
    let bounds = ctx.part_mesh.aabb()?;
    if p.z >= bounds.max.z - ctx.options.clearance_mm {
        return Ok(());
    }
    let hit = ctx.bvh.min_distance_to_point(ctx.part_mesh, p)?;
    if hit.distance + ctx.options.clearance_mm < ctx.tool_radius {
        return Err(CamError::CutGouge {
            operation: ctx.op_name.to_owned(),
            move_index,
            distance_mm: hit.distance,
        });
    }
    Ok(())
}

fn check_cut_arc_gouge(
    ctx: &CheckCtx<'_>,
    start: Vec3,
    end: Vec3,
    center_offset_xy: [f64; 2],
    cw: bool,
    move_index: usize,
) -> Result<(), CamError> {
    let cx = start.x + center_offset_xy[0];
    let cy = start.y + center_offset_xy[1];
    let r = center_offset_xy[0].hypot(center_offset_xy[1]);
    let a0 = (start.y - cy).atan2(start.x - cx);
    let a1 = (end.y - cy).atan2(end.x - cx);
    let mut sweep = if cw { a0 - a1 } else { a1 - a0 };
    if sweep <= SEG_EPS {
        sweep += core::f64::consts::TAU;
    }
    let sag = ctx.options.arc_tolerance_mm.max(1e-3);
    let max_dtheta = if r > sag {
        2.0 * (1.0 - sag / r).clamp(-1.0, 1.0).acos()
    } else {
        core::f64::consts::FRAC_PI_4
    };
    let step_angle = max_dtheta.max(core::f64::consts::PI / 64.0);
    let raw_steps = (sweep / step_angle).ceil();
    let step_count = if raw_steps.is_finite() {
        let clamped = raw_steps.clamp(4.0, 64.0);
        let mut s = 4_u32;
        while s < 64 && f64::from(s) < clamped {
            s = s.saturating_add(1);
        }
        s
    } else {
        8_u32
    };
    let sign = if cw { -1.0 } else { 1.0 };
    let mut prev = start;
    for k in 1..=step_count {
        let frac = f64::from(k) / f64::from(step_count);
        let theta = a0 + sign * sweep * frac;
        let pt = Vec3::new(cx + r * theta.cos(), cy + r * theta.sin(), start.z + (end.z - start.z) * frac);
        check_point_gouge(ctx, pt, move_index)?;
        let seg = pt - prev;
        let len = seg.norm();
        if len > SEG_EPS {
            let bounds = ctx.part_mesh.aabb()?;
            if pt.z < bounds.max.z - ctx.options.clearance_mm
                && prev.z < bounds.max.z - ctx.options.clearance_mm
                && let Some(hit) = ctx.bvh.raycast(ctx.part_mesh, prev, seg.scale(1.0 / len), len)?
            {
                return Err(CamError::CutGouge {
                    operation: ctx.op_name.to_owned(),
                    move_index,
                    distance_mm: hit.distance,
                });
            }
        }
        prev = pt;
    }
    Ok(())
}

fn check_cut_segment_gouge(
    ctx: &CheckCtx<'_>,
    start: Vec3,
    end: Vec3,
    move_index: usize,
) -> Result<(), CamError> {
    let delta = end - start;
    let len = delta.norm();
    check_point_gouge(ctx, end, move_index)?;
    if len <= SEG_EPS {
        return Ok(());
    }
    let bounds = ctx.part_mesh.aabb()?;
    if end.z >= bounds.max.z - ctx.options.clearance_mm {
        return Ok(());
    }
    let dir = delta.scale(1.0 / len);
    if let Some(hit) = ctx.bvh.raycast(ctx.part_mesh, start, dir, len)? {
        return Err(CamError::CutGouge {
            operation: ctx.op_name.to_owned(),
            move_index,
            distance_mm: hit.distance,
        });
    }
    Ok(())
}
