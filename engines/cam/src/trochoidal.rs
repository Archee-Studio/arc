use crate::geom::{Point2, Point3};
use std::f64::consts::{PI, TAU};
use thiserror::Error;

const ARC_TOL: f64 = 1e-9;
const ARC_TOL_SQ: f64 = 1e-18;
const MM_MIN_TO_S: f64 = 1.0 / 60.0;
const MRR_CM3: f64 = 0.001;
const KW_DIV: f64 = 1.0 / 60_000.0;
const TORQUE_K: f64 = 30_000.0 / PI;
const RPM_K: f64 = 1000.0 / PI;
const MAX_LOOPS: u32 = 100_000;
const MIN_R_OFF: f64 = 1e-4;
const MAX_R: f64 = 2.5;

#[derive(Clone, Debug, Error, PartialEq)]
pub enum TrochoidalError {
    #[error("{0} must be positive, got {1}")]
    NotPositive(&'static str, f64),
    #[error("{0} must be non-negative, got {1}")]
    Negative(&'static str, f64),
    #[error("slot width {width} <= cutter diameter {diameter}")]
    SlotTooNarrow { width: f64, diameter: f64 },
    #[error("slot length {length} < min {min_length}")]
    SlotTooShort { length: f64, min_length: f64 },
    #[error("engagement angle {deg} not in (0, 180]")]
    InvalidEngagementAngle { deg: f64 },
    #[error("stepover {ae} > cutter diameter {diameter}")]
    StepoverTooLarge { ae: f64, diameter: f64 },
    #[error("flute count must be >= 1")]
    ZeroFlutes,
    #[error("damping ratio {zeta} not in (0, 1)")]
    InvalidDampingRatio { zeta: f64 },
    #[error("invalid sweep size")]
    InvalidSweepSize,
    #[error("loop count exceeds bound")]
    TooManyLoops,
    #[error("invalid z planes {z_cut}..{z_rapid}")]
    InvalidZPlanes { z_cut: f64, z_rapid: f64 },
    #[error("invalid move")]
    InvalidMove,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RadialLimit {
    MaxEngagementDeg(f64),
    MaxStepoverMm(f64),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ToolMove {
    Rapid {
        to: Point3,
    },
    Feed {
        to: Point3,
        feed_mm_min: f64,
    },
    ArcCw {
        to: Point3,
        center: Point2,
        radius: f64,
        feed_mm_min: f64,
    },
    ArcCcw {
        to: Point3,
        center: Point2,
        radius: f64,
        feed_mm_min: f64,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrochoidalSlotInput {
    pub slot_length_mm: f64,
    pub slot_width_mm: f64,
    pub cutter_diameter_mm: f64,
    pub radial_limit: RadialLimit,
    pub axial_depth_mm: f64,
    pub z_cut_mm: f64,
    pub z_rapid_mm: f64,
    pub feed_per_tooth_mm: f64,
    pub cutting_speed_m_min: f64,
    pub flute_count: u32,
    pub max_chip_thinning_factor: f64,
    pub kc1_1_n_mm2: f64,
    pub kienzle_mc: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TrochoidalSlotResult {
    pub moves: Vec<ToolMove>,
    pub start: Point3,
    pub loop_count: u32,
    pub loop_radius_mm: f64,
    pub stepover_mm: f64,
    pub max_engagement_deg: f64,
    pub spindle_rpm: f64,
    pub chip_thinning_factor: f64,
    pub effective_fz_mm: f64,
    pub feedrate_mm_min: f64,
    pub cutting_length_mm: f64,
    pub rapid_length_mm: f64,
    pub mrr_cm3_min: f64,
    pub specific_cutting_force_n_mm2: f64,
    pub cutting_power_kw: f64,
    pub spindle_torque_nm: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChatterInput {
    pub natural_freq_hz: f64,
    pub damping_ratio: f64,
    pub modal_stiffness_n_m: f64,
    pub flute_count: u32,
    pub k_t_pa: f64,
    pub k_r_ratio: f64,
    pub lobe_count: u32,
    pub samples_per_lobe: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StabilityLobePoint {
    pub lobe: u32,
    pub chatter_freq_hz: f64,
    pub spindle_rpm: f64,
    pub critical_depth_m: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StabilityLobeResult {
    pub points: Vec<StabilityLobePoint>,
    pub min_re_g_m_n: f64,
    pub analytical_b_min_m: f64,
    pub achieved_b_min_m: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ChatterCheck {
    Stable { limit_depth_m: f64, margin_m: f64 },
    ChatterRisk { limit_depth_m: f64, excess_m: f64 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkMaterial {
    Aluminum6061T6,
    Steel4140,
    Stainless304,
    TitaniumTi6Al4V,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolSubstrate {
    Hss,
    UncoatedCarbide,
    CoatedCarbide,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TaylorConstants {
    pub c: f64,
    pub alpha: f64,
    pub beta: f64,
    pub gamma: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ToolLifeInput {
    pub material: WorkMaterial,
    pub substrate: ToolSubstrate,
    pub cutting_speed_m_min: f64,
    pub feed_per_tooth_mm: f64,
    pub axial_depth_mm: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MotionLimits {
    pub max_accel_mm_s2: f64,
    pub rapid_speed_mm_min: f64,
    pub tool_change_time_s: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CycleTimeResult {
    pub cutting_time_s: f64,
    pub rapid_time_s: f64,
    pub tool_change_time_s: f64,
    pub total_time_s: f64,
    pub cutting_length_mm: f64,
    pub rapid_length_mm: f64,
    pub air_cut_ratio: f64,
    pub tool_wear_fraction: f64,
}

#[derive(Clone, Copy)]
enum ArcDir {
    Cw,
    Ccw,
}

fn req_pos(n: &'static str, v: f64) -> Result<f64, TrochoidalError> {
    if v.is_finite() && v > 0.0 {
        Ok(v)
    } else {
        Err(TrochoidalError::NotPositive(n, v))
    }
}

fn req_nn(n: &'static str, v: f64) -> Result<f64, TrochoidalError> {
    if v.is_finite() && v >= 0.0 {
        Ok(v)
    } else {
        Err(TrochoidalError::Negative(n, v))
    }
}

fn ceil_u32(val: f64) -> Result<u32, TrochoidalError> {
    if !val.is_finite() || val < 0.0 || val > f64::from(MAX_LOOPS) {
        return Err(TrochoidalError::TooManyLoops);
    }
    let (mut lo, mut hi) = (0u32, MAX_LOOPS);
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if f64::from(mid) < val {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    Ok(lo)
}

fn resolve_ae(limit: RadialLimit, r_c: f64, dia: f64) -> Result<f64, TrochoidalError> {
    match limit {
        RadialLimit::MaxEngagementDeg(deg) => {
            if !deg.is_finite() || deg <= 0.0 || deg > 180.0 {
                return Err(TrochoidalError::InvalidEngagementAngle { deg });
            }
            Ok(r_c * (1.0 - deg.to_radians().cos()))
        }
        RadialLimit::MaxStepoverMm(ae) => {
            let v = req_pos("ae", ae)?;
            if v > dia {
                return Err(TrochoidalError::StepoverTooLarge {
                    ae: v,
                    diameter: dia,
                });
            }
            Ok(v)
        }
    }
}

fn arc_sweep(c: Point2, s: Point2, e: Point2, dir: ArcDir) -> f64 {
    let (fx, fy, tx, ty) = (s.x - c.x, s.y - c.y, e.x - c.x, e.y - c.y);
    let (dx, dy) = (fx - tx, fy - ty);
    if dx * dx + dy * dy <= ARC_TOL_SQ {
        return TAU;
    }
    let (a0, a1) = (fy.atan2(fx), ty.atan2(tx));
    let d = match dir {
        ArcDir::Cw => a0 - a1,
        ArcDir::Ccw => a1 - a0,
    };
    if d <= 0.0 { d + TAU } else { d }
}

fn validate_slot(inp: &TrochoidalSlotInput) -> Result<(f64, f64, f64), TrochoidalError> {
    let len = req_pos("len", inp.slot_length_mm)?;
    let w = req_pos("width", inp.slot_width_mm)?;
    let d = req_pos("dia", inp.cutter_diameter_mm)?;
    req_pos("ap", inp.axial_depth_mm)?;
    req_pos("fz", inp.feed_per_tooth_mm)?;
    req_pos("vc", inp.cutting_speed_m_min)?;
    req_pos("cap", inp.max_chip_thinning_factor)?;
    req_pos("kc", inp.kc1_1_n_mm2)?;
    req_nn("mc", inp.kienzle_mc)?;
    if inp.flute_count == 0 {
        return Err(TrochoidalError::ZeroFlutes);
    }
    if !inp.z_cut_mm.is_finite() || !inp.z_rapid_mm.is_finite() || inp.z_rapid_mm <= inp.z_cut_mm {
        return Err(TrochoidalError::InvalidZPlanes {
            z_cut: inp.z_cut_mm,
            z_rapid: inp.z_rapid_mm,
        });
    }
    if w <= d {
        return Err(TrochoidalError::SlotTooNarrow {
            width: w,
            diameter: d,
        });
    }
    let min_l = w - d;
    if len < min_l {
        return Err(TrochoidalError::SlotTooShort {
            length: len,
            min_length: min_l,
        });
    }
    Ok((len, w, d))
}

pub fn generate_trochoidal_slot(
    inp: &TrochoidalSlotInput,
) -> Result<TrochoidalSlotResult, TrochoidalError> {
    let (len, w, d) = validate_slot(inp)?;
    let r_c = d * 0.5;
    let ae_max = resolve_ae(inp.radial_limit, r_c, d)?;
    let loop_r = (w - d) * 0.5;
    let span = (len - 2.0 * loop_r).max(0.0);
    let steps = if span > ARC_TOL {
        ceil_u32(span / ae_max)?.max(1)
    } else {
        0
    };
    let ae = if steps > 0 {
        span / f64::from(steps)
    } else {
        ae_max.min(d)
    };
    let loops = steps + 1;
    let eng_deg = (1.0 - ae / r_c).clamp(-1.0, 1.0).acos().to_degrees();
    let ctf = (d / ae).sqrt().min(inp.max_chip_thinning_factor.max(1.0));
    let fz_eff = inp.feed_per_tooth_mm * ctf;
    let rpm = RPM_K * inp.cutting_speed_m_min / d;
    let feed = rpm * f64::from(inp.flute_count) * fz_eff;
    let rep_f = feed * 1.5;
    let mrr = ae * inp.axial_depth_mm * feed * MRR_CM3;
    let kc = inp.kc1_1_n_mm2 * inp.feed_per_tooth_mm.powf(-inp.kienzle_mc);
    let kw = mrr * kc * KW_DIV;
    let torque = TORQUE_K * kw / rpm;
    let mut moves = Vec::with_capacity(usize::try_from(loops).unwrap_or(1) * 3 + 4);
    let cx0 = loop_r;
    let start = Point3::new(cx0, -loop_r, inp.z_rapid_mm);
    moves.push(ToolMove::Rapid { to: start });
    moves.push(ToolMove::Feed {
        to: Point3::new(cx0, -loop_r, inp.z_cut_mm),
        feed_mm_min: feed * 0.5,
    });
    let mut cut_l = inp.z_rapid_mm - inp.z_cut_mm;
    let mut last_cx = cx0;
    for i in 0..loops {
        let cx = cx0 + f64::from(i) * ae;
        let ctr = Point2::new(cx, 0.0);
        moves.push(ToolMove::ArcCcw {
            to: Point3::new(cx, loop_r, inp.z_cut_mm),
            center: ctr,
            radius: loop_r,
            feed_mm_min: feed,
        });
        moves.push(ToolMove::ArcCcw {
            to: Point3::new(cx, -loop_r, inp.z_cut_mm),
            center: ctr,
            radius: loop_r,
            feed_mm_min: rep_f,
        });
        cut_l += TAU * loop_r;
        if i + 1 < loops {
            let nx = cx0 + f64::from(i + 1) * ae;
            moves.push(ToolMove::Feed {
                to: Point3::new(nx, -loop_r, inp.z_cut_mm),
                feed_mm_min: rep_f,
            });
            cut_l += nx - cx;
        }
        last_cx = cx;
    }
    let er = loop_r * 0.5;
    moves.push(ToolMove::ArcCw {
        to: Point3::new(last_cx, 0.0, inp.z_cut_mm),
        center: Point2::new(last_cx, -er),
        radius: er,
        feed_mm_min: rep_f,
    });
    cut_l += PI * er;
    moves.push(ToolMove::Rapid {
        to: Point3::new(last_cx, 0.0, inp.z_rapid_mm),
    });
    Ok(TrochoidalSlotResult {
        moves,
        start,
        loop_count: loops,
        loop_radius_mm: loop_r,
        stepover_mm: ae,
        max_engagement_deg: eng_deg,
        spindle_rpm: rpm,
        chip_thinning_factor: ctf,
        effective_fz_mm: fz_eff,
        feedrate_mm_min: feed,
        cutting_length_mm: cut_l,
        rapid_length_mm: inp.z_rapid_mm - inp.z_cut_mm,
        mrr_cm3_min: mrr,
        specific_cutting_force_n_mm2: kc,
        cutting_power_kw: kw,
        spindle_torque_nm: torque,
    })
}

fn validate_chatter(inp: &ChatterInput) -> Result<(usize, usize), TrochoidalError> {
    req_pos("fn", inp.natural_freq_hz)?;
    req_pos("km", inp.modal_stiffness_n_m)?;
    req_pos("kt", inp.k_t_pa)?;
    req_nn("kr", inp.k_r_ratio)?;
    if inp.flute_count == 0 {
        return Err(TrochoidalError::ZeroFlutes);
    }
    if !inp.damping_ratio.is_finite() || inp.damping_ratio <= 0.0 || inp.damping_ratio >= 1.0 {
        return Err(TrochoidalError::InvalidDampingRatio {
            zeta: inp.damping_ratio,
        });
    }
    if inp.lobe_count == 0 || inp.samples_per_lobe < 4 {
        return Err(TrochoidalError::InvalidSweepSize);
    }
    let n =
        usize::try_from(inp.samples_per_lobe).map_err(|_err| TrochoidalError::InvalidSweepSize)?;
    let l = usize::try_from(inp.lobe_count).map_err(|_err| TrochoidalError::InvalidSweepSize)?;
    Ok((n, l))
}

#[inline]
fn eval_frf(r: f64, inv_km: f64, tz: f64, tz2: f64, neg_k: f64) -> (f64, f64, f64) {
    let r2 = r * r;
    let om = 1.0 - r2;
    let inv_d = inv_km / (om * om + tz2 * r2);
    let re = om * inv_d;
    let im = -(tz * r) * inv_d;
    (re, neg_k / re, PI + 2.0 * (im / re).atan())
}

pub fn stability_lobes_into(
    inp: &ChatterInput,
    ratios: &mut [f64],
    re_gs: &mut [f64],
    b_lims: &mut [f64],
    eps_buf: &mut [f64],
    out: &mut Vec<StabilityLobePoint>,
) -> Result<StabilityLobeResult, TrochoidalError> {
    let (n, lobes) = validate_chatter(inp)?;
    if ratios.len() < n || re_gs.len() < n || b_lims.len() < n || eps_buf.len() < n {
        return Err(TrochoidalError::InvalidSweepSize);
    }
    let tz = 2.0 * inp.damping_ratio;
    let tz2 = tz * tz;
    let inv_km = 1.0 / inp.modal_stiffness_n_m;
    let zf = f64::from(inp.flute_count);
    let neg_k = -0.5 / (inp.k_t_pa * zf);
    let rpm_s = (60.0 * TAU * inp.natural_freq_hz) / zf;
    let r_min = (1.0 + tz).sqrt();
    let r0 = 1.0 + MIN_R_OFF;
    let dr = (MAX_R - r0) / f64::from(inp.samples_per_lobe - 1);
    let (mut slot, mut best) = (0usize, f64::INFINITY);
    for (i, dst) in ratios.iter_mut().take(n).enumerate() {
        let r = r0 + f64::from(u32::try_from(i).unwrap_or(0)) * dr;
        *dst = r;
        let d = (r - r_min).abs();
        if d < best {
            best = d;
            slot = i;
        }
    }
    if let Some(p) = ratios.get_mut(slot) {
        *p = r_min;
    }

    let mut b_hit = f64::INFINITY;
    let full = n - (n % 4);
    for i in (0..full).step_by(4) {
        let (Some(&a), Some(&b), Some(&c), Some(&d)) = (
            ratios.get(i),
            ratios.get(i + 1),
            ratios.get(i + 2),
            ratios.get(i + 3),
        ) else {
            break;
        };
        let (g0, b0, e0) = eval_frf(a, inv_km, tz, tz2, neg_k);
        let (g1, b1, e1) = eval_frf(b, inv_km, tz, tz2, neg_k);
        let (g2, b2, e2) = eval_frf(c, inv_km, tz, tz2, neg_k);
        let (g3, b3, e3) = eval_frf(d, inv_km, tz, tz2, neg_k);
        if let Some(s) = re_gs.get_mut(i..i + 4) {
            s.copy_from_slice(&[g0, g1, g2, g3]);
        }
        if let Some(s) = b_lims.get_mut(i..i + 4) {
            s.copy_from_slice(&[b0, b1, b2, b3]);
        }
        if let Some(s) = eps_buf.get_mut(i..i + 4) {
            s.copy_from_slice(&[e0, e1, e2, e3]);
        }
        b_hit = b_hit.min(b0.min(b1).min(b2.min(b3)));
    }
    for i in full..n {
        if let Some(&r) = ratios.get(i) {
            let (g, b, e) = eval_frf(r, inv_km, tz, tz2, neg_k);
            if let Some(s) = re_gs.get_mut(i) {
                *s = g;
            }
            if let Some(s) = b_lims.get_mut(i) {
                *s = b;
            }
            if let Some(s) = eps_buf.get_mut(i) {
                *s = e;
            }
            b_hit = b_hit.min(b);
        }
    }

    out.clear();
    let total = lobes.saturating_mul(n);
    if out.capacity() < total {
        out.reserve(total - out.capacity());
    }
    for lobe in 0..inp.lobe_count {
        let tk = TAU * f64::from(lobe);
        for ((&r, &b), &e) in ratios
            .iter()
            .take(n)
            .zip(b_lims.iter().take(n))
            .zip(eps_buf.iter().take(n))
        {
            out.push(StabilityLobePoint {
                lobe,
                chatter_freq_hz: inp.natural_freq_hz * r,
                spindle_rpm: (rpm_s * r) / (tk + e),
                critical_depth_m: b,
            });
        }
    }
    let min_re = -inv_km / (4.0 * inp.damping_ratio * (1.0 + inp.damping_ratio));
    Ok(StabilityLobeResult {
        points: Vec::new(),
        min_re_g_m_n: min_re,
        analytical_b_min_m: neg_k / min_re,
        achieved_b_min_m: b_hit,
    })
}

pub fn stability_lobes(inp: &ChatterInput) -> Result<StabilityLobeResult, TrochoidalError> {
    let (n, l) = validate_chatter(inp)?;
    let (mut r, mut g, mut b, mut e) = (vec![0.0; n], vec![0.0; n], vec![0.0; n], vec![0.0; n]);
    let mut pts = Vec::with_capacity(l.saturating_mul(n));
    let mut res = stability_lobes_into(inp, &mut r, &mut g, &mut b, &mut e, &mut pts)?;
    res.points = pts;
    Ok(res)
}

pub fn check_chatter(lobes: &[StabilityLobePoint], rpm: f64, depth_m: f64) -> ChatterCheck {
    let (mut min_l, mut near_l, mut near_g) = (f64::INFINITY, f64::INFINITY, f64::INFINITY);
    for pt in lobes {
        let gap = (pt.spindle_rpm - rpm).abs();
        if gap < near_g {
            near_g = gap;
            near_l = pt.critical_depth_m;
        }
        if gap <= rpm * 0.015 && pt.critical_depth_m < min_l {
            min_l = pt.critical_depth_m;
        }
    }
    let lim = if min_l.is_finite() { min_l } else { near_l };
    if depth_m <= lim {
        ChatterCheck::Stable {
            limit_depth_m: lim,
            margin_m: lim - depth_m,
        }
    } else {
        ChatterCheck::ChatterRisk {
            limit_depth_m: lim,
            excess_m: depth_m - lim,
        }
    }
}

pub const fn taylor_constants(m: WorkMaterial) -> TaylorConstants {
    match m {
        WorkMaterial::Aluminum6061T6 => TaylorConstants {
            c: 92_600_000.0,
            alpha: 3.0,
            beta: 0.40,
            gamma: 0.20,
        },
        WorkMaterial::Steel4140 => TaylorConstants {
            c: 103_800_000.0,
            alpha: 4.0,
            beta: 0.45,
            gamma: 0.25,
        },
        WorkMaterial::Stainless304 => TaylorConstants {
            c: 99_900_000.0,
            alpha: 4.5,
            beta: 0.50,
            gamma: 0.25,
        },
        WorkMaterial::TitaniumTi6Al4V => TaylorConstants {
            c: 66_600_000.0,
            alpha: 5.0,
            beta: 0.55,
            gamma: 0.30,
        },
    }
}

pub const fn substrate_multiplier(s: ToolSubstrate) -> f64 {
    match s {
        ToolSubstrate::Hss => 1.0,
        ToolSubstrate::UncoatedCarbide => 2.2,
        ToolSubstrate::CoatedCarbide => 3.5,
    }
}

pub fn estimate_tool_life(inp: &ToolLifeInput) -> Result<f64, TrochoidalError> {
    let vc = req_pos("vc", inp.cutting_speed_m_min)?;
    let fz = req_pos("fz", inp.feed_per_tooth_mm)?;
    let ap = req_pos("ap", inp.axial_depth_mm)?;
    let tc = taylor_constants(inp.material);
    Ok((tc.c * substrate_multiplier(inp.substrate))
        / (vc.powf(tc.alpha) * fz.powf(tc.beta) * ap.powf(tc.gamma)))
}

#[inline]
fn move_t(d: f64, v: f64, inv_v: f64, inv_a: f64, d_acc: f64) -> f64 {
    if d <= 0.0 {
        0.0
    } else if d >= d_acc {
        d * inv_v + v * inv_a
    } else {
        2.0 * (d * inv_a).sqrt()
    }
}

#[inline]
fn cut_step(
    to: Point3,
    d: f64,
    feed: f64,
    inv_a: f64,
) -> Result<(f64, f64, Point3), TrochoidalError> {
    if !to.is_finite() || !feed.is_finite() || feed <= 0.0 {
        return Err(TrochoidalError::InvalidMove);
    }
    let v = feed * MM_MIN_TO_S;
    Ok((d, move_t(d, v, 1.0 / v, inv_a, v * v * inv_a), to))
}

#[inline]
fn arc_step(
    cur: Point3,
    to: Point3,
    c: Point2,
    r: f64,
    feed: f64,
    dir: ArcDir,
    inv_a: f64,
) -> Result<(f64, f64, Point3), TrochoidalError> {
    if !c.is_finite() || !r.is_finite() || r <= 0.0 {
        return Err(TrochoidalError::InvalidMove);
    }
    let (arc, dz) = (r * arc_sweep(c, cur.xy(), to.xy(), dir), to.z - cur.z);
    cut_step(to, (arc * arc + dz * dz).sqrt(), feed, inv_a)
}

pub fn estimate_cycle_time(
    moves: &[ToolMove],
    start: Point3,
    limits: &MotionLimits,
    tool_life_min: f64,
) -> Result<CycleTimeResult, TrochoidalError> {
    let inv_a = 1.0 / req_pos("accel", limits.max_accel_mm_s2)?;
    let rv = req_pos("rapid", limits.rapid_speed_mm_min)? * MM_MIN_TO_S;
    let tc_s = req_nn("tc", limits.tool_change_time_s)?;
    let life = req_pos("life", tool_life_min)?;
    if !start.is_finite() {
        return Err(TrochoidalError::InvalidMove);
    }
    let (inv_rv, rd_acc) = (1.0 / rv, rv * rv * inv_a);
    let (mut cur, mut ct, mut rt, mut cl, mut rl) = (start, 0.0, 0.0, 0.0, 0.0);
    for mv in moves {
        match *mv {
            ToolMove::Rapid { to } => {
                if !to.is_finite() {
                    return Err(TrochoidalError::InvalidMove);
                }
                let d = cur.distance(to);
                rl += d;
                rt += move_t(d, rv, inv_rv, inv_a, rd_acc);
                cur = to;
            }
            ToolMove::Feed { to, feed_mm_min } => {
                let (d, t, nx) = cut_step(to, cur.distance(to), feed_mm_min, inv_a)?;
                cl += d;
                ct += t;
                cur = nx;
            }
            ToolMove::ArcCw {
                to,
                center,
                radius,
                feed_mm_min,
            } => {
                let (d, t, nx) = arc_step(cur, to, center, radius, feed_mm_min, ArcDir::Cw, inv_a)?;
                cl += d;
                ct += t;
                cur = nx;
            }
            ToolMove::ArcCcw {
                to,
                center,
                radius,
                feed_mm_min,
            } => {
                let (d, t, nx) =
                    arc_step(cur, to, center, radius, feed_mm_min, ArcDir::Ccw, inv_a)?;
                cl += d;
                ct += t;
                cur = nx;
            }
        }
    }
    let mt = ct + rt;
    Ok(CycleTimeResult {
        cutting_time_s: ct,
        rapid_time_s: rt,
        tool_change_time_s: tc_s,
        total_time_s: mt + tc_s,
        cutting_length_mm: cl,
        rapid_length_mm: rl,
        air_cut_ratio: if mt > 0.0 { rt / mt } else { 0.0 },
        tool_wear_fraction: (ct * MM_MIN_TO_S) / life,
    })
}

#[cfg(test)]
#[path = "trochoidal.test.rs"]
mod tests;
