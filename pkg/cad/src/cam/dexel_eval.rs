use std::collections::BTreeMap;

use arc_kernel::geom::Vec3;
use arc_kernel::mesh::TriMesh;

use crate::cam::dexel::{CutterShape, MutableTriDexel, TriDexel, axis_diff_max};
use crate::cam::error::CamError;
use crate::cam::model::{StockBox, Tool, ToolKind};
use crate::cam::toolpath::{Move, Toolpath};

const DEFAULT_RAPID_CRASH_MM: f64 = 0.05;
const DEFAULT_MAX_GOUGE_MM: f64 = 0.05;
const TOOL_CHANGE_SEC: f64 = 8.0;
const INSERT_COST_USD: f64 = 12.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DexelOptions {
    pub step_mm: Option<f64>,
    pub rapid_mm_min: f64,
    pub hourly_rate_usd: f64,
    pub taylor_life_min: f64,
    pub fail_on_gouge: bool,
    pub fail_on_rapid_crash: bool,
}

impl Default for DexelOptions {
    fn default() -> Self {
        Self {
            step_mm: None,
            rapid_mm_min: 10_000.0,
            hourly_rate_usd: 75.0,
            taylor_life_min: 45.0,
            fail_on_gouge: true,
            fail_on_rapid_crash: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DexelReport {
    pub step_mm: f64,
    pub remaining_stock_mm3: f64,
    pub target_volume_mm3: f64,
    pub excess_volume_mm3: f64,
    pub max_gouge_mm: f64,
    pub max_cusp_mm: f64,
    pub rapid_crash_mm: f64,
    pub air_cut_pct: f64,
    pub cut_time_sec: f64,
    pub rapid_time_sec: f64,
    pub estimated_cost_usd: f64,
    pub tool_changes: usize,
}

fn pick_step(stock: &StockBox, override_step: Option<f64>) -> f64 {
    if let Some(s) = override_step {
        return s.clamp(0.15, 2.0);
    }
    let ext = stock.stock_bounds.extents();
    let max_ext = ext.x.max(ext.y).max(ext.z);
    (max_ext / 64.0).clamp(0.25, 1.5)
}

fn cutter_for(tool: &Tool) -> CutterShape {
    let r = tool.radius_mm();
    let h = tool.flute_length_mm.max(r * 2.0);
    match tool.kind {
        ToolKind::Ballnose => CutterShape::Ball { radius_mm: r, height_mm: h },
        ToolKind::Endmill | ToolKind::Drill => CutterShape::Flat { radius_mm: r, height_mm: h },
    }
}

fn arc_points(start: Vec3, end: Vec3, offset: [f64; 2], cw: bool) -> Vec<Vec3> {
    let cx = start.x + offset[0];
    let cy = start.y + offset[1];
    let r = offset[0].hypot(offset[1]);
    let a0 = (start.y - cy).atan2(start.x - cx);
    let a1 = (end.y - cy).atan2(end.x - cx);
    let mut sweep = if cw { a0 - a1 } else { a1 - a0 };
    if sweep <= 1e-9 {
        sweep += core::f64::consts::TAU;
    }
    let sag = 0.05;
    let dtheta = if r > sag { 2.0 * (1.0 - sag / r).clamp(-1.0, 1.0).acos() } else { 0.4 };
    let raw_steps = (sweep / dtheta.max(0.1)).ceil().clamp(4.0, 48.0);
    let mut steps = 4_u32;
    while steps < 48 && f64::from(steps) < raw_steps {
        steps = steps.saturating_add(1);
    }
    let sign = if cw { -1.0 } else { 1.0 };
    let mut out = Vec::with_capacity(usize::try_from(steps).unwrap_or(8));
    for k in 1..=steps {
        let f = f64::from(k) / f64::from(steps);
        let th = a0 + sign * sweep * f;
        out.push(Vec3::new(cx + r * th.cos(), cy + r * th.sin(), start.z + (end.z - start.z) * f));
    }
    out
}

pub fn verify_toolpath_dexel(
    toolpath: &Toolpath,
    tools: &[Tool],
    stock: &StockBox,
    target_mesh: &TriMesh,
    options: DexelOptions,
) -> Result<DexelReport, CamError> {
    let step = pick_step(stock, options.step_mm);
    let mut sim = MutableTriDexel::from_box(stock.stock_bounds, step);
    let target = TriDexel::from_mesh(target_mesh, stock.stock_bounds, step)?;
    let mut tool_map = BTreeMap::new();
    for t in tools {
        let _old = tool_map.insert(t.number, *t);
    }
    let mut total_cut_len = 0.0_f64;
    let mut air_cut_len = 0.0_f64;
    let mut cut_time_sec = 0.0_f64;
    let mut rapid_time_sec = 0.0_f64;
    let mut rapid_crash_mm = 0.0_f64;
    let mut prev_tool: Option<u16> = None;
    let mut tool_changes = 0_usize;
    let sample_step = (step * 0.85).max(0.25);

    for op in &toolpath.operations {
        let Some(tool) = tool_map.get(&op.tool_number).copied() else {
            return Err(CamError::UnknownTool {
                operation: op.name.clone(),
                tool_number: op.tool_number,
            });
        };
        if prev_tool != Some(op.tool_number) {
            tool_changes = tool_changes.saturating_add(1);
            prev_tool = Some(op.tool_number);
        }
        let cutter = cutter_for(&tool);
        let mut cur: Option<Vec3> = None;
        for (mv_idx, mv) in op.moves.iter().copied().enumerate() {
            match mv {
                Move::Rapid { to } => {
                    let start = cur.unwrap_or_else(|| Vec3::new(to.x, to.y, op.safe_z));
                    let len = start.distance(to);
                    let steps = (len / sample_step).ceil().clamp(1.0, 256.0);
                    let mut k = 0.0_f64;
                    while k <= steps {
                        let p = start + (to - start).scale(k / steps);
                        let ov = sim.probe_overlap(p, cutter);
                        if ov > rapid_crash_mm {
                            rapid_crash_mm = ov;
                        }
                        if options.fail_on_rapid_crash && ov > DEFAULT_RAPID_CRASH_MM {
                            return Err(CamError::RapidThroughStock {
                                operation: op.name.clone(),
                                move_index: mv_idx,
                                at_mm: ov,
                            });
                        }
                        k += 1.0;
                    }
                    rapid_time_sec += (len / options.rapid_mm_min.max(1.0)) * 60.0;
                    cur = Some(to);
                }
                Move::Linear { to, feed_mm_min } => {
                    let start = cur.unwrap_or_else(|| Vec3::new(to.x, to.y, op.safe_z));
                    let len = start.distance(to);
                    let steps = (len / sample_step).ceil().clamp(1.0, 256.0);
                    let mut removed = 0.0_f64;
                    let mut k = 0.0_f64;
                    while k <= steps {
                        let p = start + (to - start).scale(k / steps);
                        removed += sim.subtract_cutter(p, cutter);
                        k += 1.0;
                    }
                    total_cut_len += len;
                    if removed <= 1e-6 {
                        air_cut_len += len;
                    }
                    cut_time_sec += (len / feed_mm_min.max(1.0)) * 60.0;
                    cur = Some(to);
                }
                Move::ArcCw { to, center_offset_xy, feed_mm_min }
                | Move::ArcCcw { to, center_offset_xy, feed_mm_min } => {
                    let start = cur.unwrap_or_else(|| Vec3::new(to.x, to.y, op.safe_z));
                    let pts = arc_points(start, to, center_offset_xy, matches!(mv, Move::ArcCw { .. }));
                    let mut prev = start;
                    for next in pts {
                        let len = prev.distance(next);
                        let removed = sim.subtract_cutter(next, cutter);
                        total_cut_len += len;
                        if removed <= 1e-6 {
                            air_cut_len += len;
                        }
                        cut_time_sec += (len / feed_mm_min.max(1.0)) * 60.0;
                        prev = next;
                    }
                    cur = Some(to);
                }
                Move::Drill { xy, r_plane_z, depth_z, feed_mm_min, .. }
                | Move::Tap { xy, r_plane_z, depth_z, feed_mm_min, .. } => {
                    let top = Vec3::new(xy[0], xy[1], r_plane_z);
                    let bot = Vec3::new(xy[0], xy[1], depth_z);
                    let len = (r_plane_z - depth_z).abs();
                    let removed = sim.subtract_cutter(bot, cutter) + sim.subtract_cutter(top, cutter);
                    total_cut_len += len;
                    if removed <= 1e-6 {
                        air_cut_len += len;
                    }
                    cut_time_sec += (len / feed_mm_min.max(1.0)) * 60.0;
                    cur = Some(Vec3::new(xy[0], xy[1], op.safe_z));
                }
            }
        }
    }

    let final_stock = sim.snapshot();
    let remaining_stock_mm3 = final_stock.volume_mm3();
    let target_volume_mm3 = target.volume_mm3();
    let excess_volume_mm3 = (remaining_stock_mm3 - target_volume_mm3).max(0.0);
    let max_gouge_mm = axis_diff_max(&target.x, &final_stock.x)
        .max(axis_diff_max(&target.y, &final_stock.y))
        .max(axis_diff_max(&target.z, &final_stock.z));
    let max_cusp_mm = axis_diff_max(&final_stock.x, &target.x)
        .max(axis_diff_max(&final_stock.y, &target.y))
        .max(axis_diff_max(&final_stock.z, &target.z));
    if options.fail_on_gouge && max_gouge_mm > DEFAULT_MAX_GOUGE_MM {
        return Err(CamError::CutGouge {
            operation: toolpath.program_name.clone(),
            move_index: 0,
            distance_mm: max_gouge_mm,
        });
    }
    let air_cut_pct = if total_cut_len > 1e-6 { (air_cut_len / total_cut_len) * 100.0 } else { 0.0 };
    let changes_f = f64::from(u32::try_from(tool_changes).unwrap_or(0));
    let total_sec = cut_time_sec + rapid_time_sec + TOOL_CHANGE_SEC * changes_f;
    let machine_cost = (total_sec / 3600.0) * options.hourly_rate_usd;
    let tool_cost = (cut_time_sec / (60.0 * options.taylor_life_min.max(1.0))) * INSERT_COST_USD;

    Ok(DexelReport {
        step_mm: step,
        remaining_stock_mm3,
        target_volume_mm3,
        excess_volume_mm3,
        max_gouge_mm,
        max_cusp_mm,
        rapid_crash_mm,
        air_cut_pct,
        cut_time_sec,
        rapid_time_sec,
        estimated_cost_usd: machine_cost + tool_cost,
        tool_changes,
    })
}
