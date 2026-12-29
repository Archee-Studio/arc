use core::f64::consts::{FRAC_PI_2, PI};

use arc_kernel::geom::Vec3;

use crate::cam::error::CamError;
use crate::cam::toolpath::{COORD_EPS, MAX_PLAN_STEPS, Move, Operation};

pub const DEFAULT_RAPID_FEED_MM_MIN: f64 = 5_000.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrochoidParams {
    pub start: [f64; 2],
    pub end: [f64; 2],
    pub slot_width_mm: f64,
    pub tool_d_mm: f64,
    pub stepover_mm: f64,
    pub feed_mm_min: f64,
    pub max_radial_engagement_pct: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TrochoidSegment {
    CutArc {
        center: [f64; 2],
        radius_mm: f64,
        start_angle_rad: f64,
        end_angle_rad: f64,
        feed_mm_min: f64,
    },
    Reposition {
        from: [f64; 2],
        to: [f64; 2],
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct TrochoidPath {
    pub loop_radius_mm: f64,
    pub effective_stepover_mm: f64,
    pub loop_count: usize,
    pub peak_engagement_angle_rad: f64,
    pub peak_engagement_pct: f64,
    pub cut_distance_mm: f64,
    pub reposition_distance_mm: f64,
    pub cycle_time_sec: f64,
    pub segments: Vec<TrochoidSegment>,
}

impl TrochoidPath {
    pub fn to_operation(
        &self,
        name: impl Into<String>,
        tool_number: u16,
        spindle_rpm: f64,
        safe_z: f64,
        cut_z: f64,
        plunge_feed_mm_min: f64,
    ) -> Result<Operation, CamError> {
        let op_name = name.into();
        if !safe_z.is_finite() || !cut_z.is_finite() || safe_z <= cut_z {
            return Err(CamError::InvalidOperation {
                name: op_name,
                reason: "safe_z must be strictly greater than cut_z",
            });
        }
        if !plunge_feed_mm_min.is_finite() || plunge_feed_mm_min <= 0.0 {
            return Err(CamError::InvalidOperation {
                name: op_name,
                reason: "plunge_feed_mm_min must be finite and > 0",
            });
        }
        if !spindle_rpm.is_finite() || spindle_rpm <= 0.0 {
            return Err(CamError::InvalidOperation {
                name: op_name,
                reason: "spindle_rpm must be finite and > 0",
            });
        }

        let mut moves = Vec::with_capacity(self.segments.len() + 3);
        let mut active_pt: Option<[f64; 2]> = None;

        for seg in &self.segments {
            match *seg {
                TrochoidSegment::CutArc {
                    center,
                    radius_mm,
                    start_angle_rad,
                    end_angle_rad,
                    feed_mm_min,
                } => {
                    let (ss, sc) = start_angle_rad.sin_cos();
                    let (es, ec) = end_angle_rad.sin_cos();
                    let start_pt = [center[0] + radius_mm * sc, center[1] + radius_mm * ss];
                    let end_pt = [center[0] + radius_mm * ec, center[1] + radius_mm * es];
                    if active_pt.is_none() {
                        moves.push(Move::Rapid { to: Vec3::new(start_pt[0], start_pt[1], safe_z) });
                        moves.push(Move::Linear {
                            to: Vec3::new(start_pt[0], start_pt[1], cut_z),
                            feed_mm_min: plunge_feed_mm_min,
                        });
                    }
                    let offset = [center[0] - start_pt[0], center[1] - start_pt[1]];
                    moves.push(Move::ArcCcw {
                        to: Vec3::new(end_pt[0], end_pt[1], cut_z),
                        center_offset_xy: offset,
                        feed_mm_min,
                    });
                    active_pt = Some(end_pt);
                }
                TrochoidSegment::Reposition { to, .. } => {
                    moves.push(Move::Rapid { to: Vec3::new(to[0], to[1], cut_z) });
                    active_pt = Some(to);
                }
            }
        }

        if let Some([lx, ly]) = active_pt {
            moves.push(Move::Rapid { to: Vec3::new(lx, ly, safe_z) });
        }

        Ok(Operation {
            name: op_name,
            tool_number,
            spindle_rpm,
            safe_z,
            moves,
        })
    }
}

pub fn generate_trochoidal_slot(params: &TrochoidParams) -> Result<TrochoidPath, CamError> {
    generate_trochoidal_slot_with_rapid(params, DEFAULT_RAPID_FEED_MM_MIN)
}

pub fn generate_trochoidal_slot_with_rapid(
    params: &TrochoidParams,
    rapid_feed_mm_min: f64,
) -> Result<TrochoidPath, CamError> {
    if !params.start[0].is_finite()
        || !params.start[1].is_finite()
        || !params.end[0].is_finite()
        || !params.end[1].is_finite()
    {
        return Err(CamError::InvalidToolpath { reason: "trochoidal endpoints must be finite" });
    }
    if !params.tool_d_mm.is_finite() || params.tool_d_mm <= 0.0 {
        return Err(CamError::InvalidTool {
            field: "tool_d_mm",
            reason: "must be finite and > 0",
        });
    }
    if !params.slot_width_mm.is_finite() || params.slot_width_mm <= params.tool_d_mm {
        return Err(CamError::InvalidToolpath {
            reason: "slot_width_mm must be strictly greater than tool_d_mm",
        });
    }
    if !params.stepover_mm.is_finite()
        || params.stepover_mm <= 0.0
        || params.stepover_mm > 0.25 * params.tool_d_mm + COORD_EPS
    {
        return Err(CamError::InvalidCuttingParams {
            field: "stepover_mm",
            reason: "must be in (0, 0.25 * tool_d_mm]",
        });
    }
    if !params.feed_mm_min.is_finite() || params.feed_mm_min <= 0.0 {
        return Err(CamError::InvalidCuttingParams {
            field: "feed_mm_min",
            reason: "must be finite and > 0",
        });
    }
    if !params.max_radial_engagement_pct.is_finite()
        || params.max_radial_engagement_pct <= 0.0
        || params.max_radial_engagement_pct > 100.0
    {
        return Err(CamError::InvalidCuttingParams {
            field: "max_radial_engagement_pct",
            reason: "must be in (0, 100]",
        });
    }
    if !rapid_feed_mm_min.is_finite() || rapid_feed_mm_min <= 0.0 {
        return Err(CamError::InvalidCuttingParams {
            field: "rapid_feed_mm_min",
            reason: "must be finite and > 0",
        });
    }

    let dx = params.end[0] - params.start[0];
    let dy = params.end[1] - params.start[1];
    let slot_len = dx.hypot(dy);
    if slot_len <= COORD_EPS {
        return Err(CamError::InvalidToolpath { reason: "slot length must be > 0" });
    }

    let loop_radius_mm = 0.5 * (params.slot_width_mm - params.tool_d_mm);
    let max_step_from_pct = params.tool_d_mm * (params.max_radial_engagement_pct / 100.0);
    let capped_step = params.stepover_mm.min(max_step_from_pct);

    let loops_f = (slot_len / capped_step).ceil();
    if !loops_f.is_finite() || loops_f < 1.0 || loops_f > 50_000.0 {
        return Err(CamError::TooManySteps { count: MAX_PLAN_STEPS, limit: MAX_PLAN_STEPS });
    }
    let loop_count = f64_to_usize_ceil(loops_f)?;
    if loop_count > MAX_PLAN_STEPS {
        return Err(CamError::TooManySteps { count: loop_count, limit: MAX_PLAN_STEPS });
    }
    let loop_count_f = u32::try_from(loop_count)
        .ok()
        .map(f64::from)
        .ok_or(CamError::CountOverflow { context: "loop_count" })?;
    let effective_stepover_mm = slot_len / loop_count_f;

    let ux = dx / slot_len;
    let uy = dy / slot_len;
    let base_angle = uy.atan2(ux);
    let a_start = base_angle - FRAC_PI_2;
    let a_end = base_angle + FRAC_PI_2;
    let (s_start, c_start) = a_start.sin_cos();
    let (s_end, c_end) = a_end.sin_cos();

    let mut segments = Vec::with_capacity(loop_count.saturating_mul(2));
    let mut cut_distance_mm = 0.0_f64;
    let mut reposition_distance_mm = 0.0_f64;
    let arc_len = PI * loop_radius_mm;

    for idx in 0..loop_count {
        let idx_f = u32::try_from(idx)
            .ok()
            .map(f64::from)
            .ok_or(CamError::CountOverflow { context: "trochoid loop index" })?;
        let dist_along = (idx_f + 1.0) * effective_stepover_mm;
        let center = [params.start[0] + ux * dist_along, params.start[1] + uy * dist_along];
        segments.push(TrochoidSegment::CutArc {
            center,
            radius_mm: loop_radius_mm,
            start_angle_rad: a_start,
            end_angle_rad: a_end,
            feed_mm_min: params.feed_mm_min,
        });
        cut_distance_mm += arc_len;

        if idx + 1 < loop_count {
            let next_along = (idx_f + 2.0) * effective_stepover_mm;
            let next_center = [
                params.start[0] + ux * next_along,
                params.start[1] + uy * next_along,
            ];
            let from = [
                center[0] + loop_radius_mm * c_end,
                center[1] + loop_radius_mm * s_end,
            ];
            let to = [
                next_center[0] + loop_radius_mm * c_start,
                next_center[1] + loop_radius_mm * s_start,
            ];
            reposition_distance_mm += (to[0] - from[0]).hypot(to[1] - from[1]);
            segments.push(TrochoidSegment::Reposition { from, to });
        }
    }

    let r_tool = 0.5 * params.tool_d_mm;
    let cos_phi = (1.0 - effective_stepover_mm / r_tool).clamp(-1.0, 1.0);
    let peak_engagement_angle_rad = cos_phi.acos();
    let peak_engagement_pct = 100.0 * effective_stepover_mm / params.tool_d_mm;
    let cycle_time_sec =
        (cut_distance_mm / params.feed_mm_min + reposition_distance_mm / rapid_feed_mm_min) * 60.0;

    Ok(TrochoidPath {
        loop_radius_mm,
        effective_stepover_mm,
        loop_count,
        peak_engagement_angle_rad,
        peak_engagement_pct,
        cut_distance_mm,
        reposition_distance_mm,
        cycle_time_sec,
        segments,
    })
}

fn f64_to_usize_ceil(value: f64) -> Result<usize, CamError> {
    let mut n = 1usize;
    while n <= MAX_PLAN_STEPS {
        let nf = u32::try_from(n)
            .ok()
            .map(f64::from)
            .ok_or(CamError::CountOverflow { context: "trochoid loop count" })?;
        if nf >= value - COORD_EPS {
            return Ok(n);
        }
        n = n.saturating_add(1);
    }
    Err(CamError::TooManySteps { count: n, limit: MAX_PLAN_STEPS })
}
