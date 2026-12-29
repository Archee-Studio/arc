use std::f64::consts::{PI, TAU};

use super::{wrap_angle_pi, Curve3D, CurveKind};
use crate::geom::error::GeomError;
use crate::geom::math::Vec3;
use crate::geom::profile::{edge_setback_scale, Profile2, ProfileCorner};

const EPS: f64 = 1e-12;
const ANGLE_EPS: f64 = 1e-9;
const SIN_SILHOUETTE_EPS: f64 = 1e-6;
const MAX_DRAFT_DEG: f64 = 89.0;

#[derive(Clone, Copy)]
enum Seg2D {
    Line { start: (f64, f64), end: (f64, f64) },
    Arc { center: (f64, f64), radius: f64, start_rad: f64, sweep_rad: f64 },
}

impl Seg2D {
    fn start(self) -> (f64, f64) {
        match self {
            Self::Line { start, .. } => start,
            Self::Arc { center, radius, start_rad, .. } => {
                let (s, c) = start_rad.sin_cos();
                (center.0 + radius * c, center.1 + radius * s)
            }
        }
    }

    fn end(self) -> (f64, f64) {
        match self {
            Self::Line { end, .. } => end,
            Self::Arc { center, radius, start_rad, sweep_rad } => {
                let (s, c) = (start_rad + sweep_rad).sin_cos();
                (center.0 + radius * c, center.1 + radius * s)
            }
        }
    }

    fn start_tangent(self) -> (f64, f64) {
        match self {
            Self::Line { start, end } => unit_dir2(start, end),
            Self::Arc { start_rad, sweep_rad, .. } => arc_tangent(start_rad, sweep_rad),
        }
    }

    fn end_tangent(self) -> (f64, f64) {
        match self {
            Self::Line { start, end } => unit_dir2(start, end),
            Self::Arc { start_rad, sweep_rad, .. } => arc_tangent(start_rad + sweep_rad, sweep_rad),
        }
    }
}

#[derive(Clone, Copy)]
struct CornerSpec {
    u1: (f64, f64),
    u2: (f64, f64),
    half: f64,
    kind: ProfileCorner,
}

#[derive(Clone, Copy)]
struct CornerOut {
    seg: Option<Seg2D>,
    p_in: (f64, f64),
    p_out: (f64, f64),
}

fn arc_tangent(angle: f64, sweep: f64) -> (f64, f64) {
    let sign = if sweep >= 0.0 { 1.0 } else { -1.0 };
    let (s, c) = angle.sin_cos();
    (-s * sign, c * sign)
}

pub(crate) fn extract_extrude(
    profile: &Profile2,
    depth: f64,
    draft_deg: f64,
    suppress_smooth_deg: f64,
) -> Result<Vec<Curve3D>, GeomError> {
    if !profile.closed {
        return Err(GeomError::InvalidGeometry { detail: "extrude profile must be closed" });
    }
    if !depth.is_finite() || depth <= 0.0 {
        return Err(GeomError::NonPositiveDimension { name: "depth", value: depth });
    }
    if !draft_deg.is_finite() || draft_deg.abs() >= MAX_DRAFT_DEG {
        return Err(GeomError::InvalidAngle { name: "draft_deg", value: draft_deg });
    }
    let mut oriented = profile.clone();
    oriented.ensure_ccw();
    let bot_segs = profile_to_segments(&oriented)?;
    let offset = depth * draft_deg.to_radians().tan();
    let top_segs = offset_segments_inward(&bot_segs, offset)?;

    let mut out = Vec::with_capacity(bot_segs.len() * 3);
    for &seg in &bot_segs {
        push_seg_on_plane(&mut out, seg, 0.0, CurveKind::Outline);
    }
    for &seg in &top_segs {
        push_seg_on_plane(&mut out, seg, depth, CurveKind::Outline);
    }
    let n = bot_segs.len();
    for i in 0..n {
        let prev = seg_at(&bot_segs, (i + n - 1) % n)?;
        let curr = seg_at(&bot_segs, i)?;
        let curr_top = seg_at(&top_segs, i)?;
        if tangent_turn_deg(prev.end_tangent(), curr.start_tangent()) >= suppress_smooth_deg {
            let b = curr.start();
            let t = curr_top.start();
            out.push(Curve3D::Line {
                start: Vec3::new(b.0, b.1, 0.0),
                end: Vec3::new(t.0, t.1, depth),
                kind: CurveKind::Crease,
            });
        }
    }
    Ok(out)
}

pub(crate) fn extract_revolve(
    profile: &Profile2,
    sweep_rad: f64,
    v_dir: Vec3,
    suppress_smooth_deg: f64,
) -> Result<Vec<Curve3D>, GeomError> {
    if !profile.closed {
        return Err(GeomError::InvalidGeometry { detail: "revolve profile must be closed" });
    }
    if !sweep_rad.is_finite() || sweep_rad <= ANGLE_EPS || sweep_rad > TAU + ANGLE_EPS {
        return Err(GeomError::InvalidAngle { name: "sweep_rad", value: sweep_rad });
    }
    let is_full = (sweep_rad - TAU).abs() <= ANGLE_EPS;
    let clamped = if is_full { TAU } else { sweep_rad };
    for p in &profile.points {
        if !p.x.is_finite() || !p.y.is_finite() {
            return Err(GeomError::NonFiniteValue);
        }
        if p.x < -EPS {
            return Err(GeomError::NegativeDimension { name: "profile_radius_m", value: p.x });
        }
    }
    let segs = profile_to_segments(profile)?;
    let mut z_min = f64::INFINITY;
    let mut z_max = f64::NEG_INFINITY;
    for &seg in &segs {
        z_min = z_min.min(seg.start().1).min(seg.end().1);
        z_max = z_max.max(seg.start().1).max(seg.end().1);
    }

    let mut out = Vec::with_capacity(segs.len() * 3 + 1);
    if z_max > z_min + EPS {
        out.push(Curve3D::Line {
            start: Vec3::new(0.0, 0.0, z_min),
            end: Vec3::new(0.0, 0.0, z_max),
            kind: CurveKind::CenterAxis,
        });
    }
    let n = segs.len();
    for i in 0..n {
        let prev = seg_at(&segs, (i + n - 1) % n)?;
        let curr = seg_at(&segs, i)?;
        let (r, z) = curr.start();
        if r > EPS && tangent_turn_deg(prev.end_tangent(), curr.start_tangent()) >= suppress_smooth_deg {
            out.push(Curve3D::Arc {
                center: Vec3::new(0.0, 0.0, z),
                axis: Vec3::UNIT_Z,
                u_dir: Vec3::UNIT_X,
                radius: r,
                start_rad: 0.0,
                sweep_rad: clamped,
                kind: CurveKind::Crease,
            });
        }
    }
    if !is_full {
        let (s, c) = clamped.sin_cos();
        for &seg in &segs {
            push_meridian(&mut out, seg, Vec3::UNIT_X, CurveKind::Outline);
            push_meridian(&mut out, seg, Vec3::new(c, s, 0.0), CurveKind::Outline);
        }
    } else {
        let cross = v_dir.cross(Vec3::UNIT_Z);
        let sin_t = cross.norm();
        if sin_t > SIN_SILHOUETTE_EPS {
            let perp = cross.scale(1.0 / sin_t);
            for &seg in &segs {
                push_meridian(&mut out, seg, perp, CurveKind::Silhouette);
                push_meridian(&mut out, seg, -perp, CurveKind::Silhouette);
            }
        }
    }
    Ok(out)
}

fn push_seg_on_plane(out: &mut Vec<Curve3D>, seg: Seg2D, z: f64, kind: CurveKind) {
    let curve = match seg {
        Seg2D::Line { start, end } => Curve3D::Line {
            start: Vec3::new(start.0, start.1, z),
            end: Vec3::new(end.0, end.1, z),
            kind,
        },
        Seg2D::Arc { center, radius, start_rad, sweep_rad } => Curve3D::Arc {
            center: Vec3::new(center.0, center.1, z),
            axis: Vec3::UNIT_Z,
            u_dir: Vec3::UNIT_X,
            radius,
            start_rad,
            sweep_rad,
            kind,
        },
    };
    out.push(curve);
}

fn push_meridian(out: &mut Vec<Curve3D>, seg: Seg2D, r_dir: Vec3, kind: CurveKind) {
    let curve = match seg {
        Seg2D::Line { start, end } => Curve3D::Line {
            start: r_dir.scale(start.0) + Vec3::UNIT_Z.scale(start.1),
            end: r_dir.scale(end.0) + Vec3::UNIT_Z.scale(end.1),
            kind,
        },
        Seg2D::Arc { center, radius, start_rad, sweep_rad } => Curve3D::Arc {
            center: r_dir.scale(center.0) + Vec3::UNIT_Z.scale(center.1),
            axis: r_dir.cross(Vec3::UNIT_Z),
            u_dir: r_dir,
            radius,
            start_rad,
            sweep_rad,
            kind,
        },
    };
    out.push(curve);
}

fn offset_segments_inward(segs: &[Seg2D], offset: f64) -> Result<Vec<Seg2D>, GeomError> {
    if offset.abs() <= EPS {
        return Ok(segs.to_vec());
    }
    let n = segs.len();
    let mut out = Vec::with_capacity(n);
    for &seg in segs {
        match seg {
            Seg2D::Line { start, end } => {
                let nrm = left_normal(start, end)?;
                out.push(Seg2D::Line {
                    start: (start.0 + nrm.0 * offset, start.1 + nrm.1 * offset),
                    end: (end.0 + nrm.0 * offset, end.1 + nrm.1 * offset),
                });
            }
            Seg2D::Arc { center, radius, start_rad, sweep_rad } => {
                let top_r = if sweep_rad >= 0.0 { radius - offset } else { radius + offset };
                if !top_r.is_finite() || top_r <= EPS {
                    return Err(GeomError::DegenerateProfile);
                }
                out.push(Seg2D::Arc { center, radius: top_r, start_rad, sweep_rad });
            }
        }
    }
    for i in 0..n {
        let j = (i + 1) % n;
        let a = seg_at(&out, i)?;
        let b = seg_at(&out, j)?;
        if let (Seg2D::Line { start: a0, end: a1 }, Seg2D::Line { start: b0, end: b1 }) = (a, b)
            && (a1.0 - b0.0).hypot(a1.1 - b0.1) > EPS
            && let Some(hit) = intersect_2d(a0, a1, b0, b1)
        {
            if let Some(sa) = out.get_mut(i) {
                *sa = Seg2D::Line { start: a0, end: hit };
            }
            if let Some(sb) = out.get_mut(j) {
                *sb = Seg2D::Line { start: hit, end: b1 };
            }
        }
    }
    Ok(out)
}

fn intersect_2d(a0: (f64, f64), a1: (f64, f64), b0: (f64, f64), b1: (f64, f64)) -> Option<(f64, f64)> {
    let da = (a1.0 - a0.0, a1.1 - a0.1);
    let db = (b1.0 - b0.0, b1.1 - b0.1);
    let denom = da.0 * db.1 - da.1 * db.0;
    if denom.abs() <= EPS {
        return None;
    }
    let dx = (b0.0 - a0.0, b0.1 - a0.1);
    let t = (dx.0 * db.1 - dx.1 * db.0) / denom;
    Some((a0.0 + t * da.0, a0.1 + t * da.1))
}

fn profile_to_segments(profile: &Profile2) -> Result<Vec<Seg2D>, GeomError> {
    let pts = &profile.points;
    let n = pts.len();
    if n < 3 {
        return Err(GeomError::DegenerateProfile);
    }
    let mut lens = Vec::with_capacity(n);
    for i in 0..n {
        let a = pts.get(i).ok_or(GeomError::IndexOverflow)?;
        let b = pts.get((i + 1) % n).ok_or(GeomError::IndexOverflow)?;
        if !a.x.is_finite() || !a.y.is_finite() {
            return Err(GeomError::NonFiniteValue);
        }
        let len = (b.x - a.x).hypot(b.y - a.y);
        if !len.is_finite() || len <= EPS {
            return Err(GeomError::DegenerateProfile);
        }
        lens.push(len);
    }

    let mut setbacks = vec![0.0_f64; n];
    let mut specs: Vec<Option<CornerSpec>> = vec![None; n];
    for i in 0..n {
        let pi = (i + n - 1) % n;
        let ni = (i + 1) % n;
        let p_prev = pts.get(pi).ok_or(GeomError::IndexOverflow)?;
        let p_curr = pts.get(i).ok_or(GeomError::IndexOverflow)?;
        let p_next = pts.get(ni).ok_or(GeomError::IndexOverflow)?;
        let li = f64_at(&lens, pi)?;
        let lo = f64_at(&lens, i)?;
        let u1 = ((p_prev.x - p_curr.x) / li, (p_prev.y - p_curr.y) / li);
        let u2 = ((p_next.x - p_curr.x) / lo, (p_next.y - p_curr.y) / lo);
        let theta = (u1.0 * u2.0 + u1.1 * u2.1).clamp(-1.0, 1.0).acos();
        if theta <= 1e-6 || (PI - theta).abs() <= 1e-6 {
            continue;
        }
        let half = 0.5 * theta;
        let desired = corner_setback(p_curr.corner, half)?;
        if desired > EPS {
            if let Some(s) = setbacks.get_mut(i) {
                *s = desired;
            }
            if let Some(sp) = specs.get_mut(i) {
                *sp = Some(CornerSpec { u1, u2, half, kind: p_curr.corner });
            }
        }
    }

    let mut scales = vec![1.0_f64; n];
    for (i, &len) in lens.iter().enumerate() {
        let j = (i + 1) % n;
        let s = edge_setback_scale(f64_at(&setbacks, i)?, f64_at(&setbacks, j)?, len);
        if s < 1.0 {
            if let Some(si) = scales.get_mut(i) {
                *si = si.min(s);
            }
            if let Some(sj) = scales.get_mut(j) {
                *sj = sj.min(s);
            }
        }
    }

    let mut outs = Vec::with_capacity(n);
    for i in 0..n {
        let p = pts.get(i).ok_or(GeomError::IndexOverflow)?;
        let t_eff = f64_at(&setbacks, i)? * f64_at(&scales, i)?;
        let spec = specs.get(i).copied().ok_or(GeomError::IndexOverflow)?;
        outs.push(build_corner((p.x, p.y), t_eff, spec));
    }

    let mut segs = Vec::with_capacity(n * 2);
    for i in 0..n {
        let cur = outs.get(i).copied().ok_or(GeomError::IndexOverflow)?;
        let nxt = outs.get((i + 1) % n).copied().ok_or(GeomError::IndexOverflow)?;
        if let Some(c_seg) = cur.seg {
            segs.push(c_seg);
        }
        if (nxt.p_in.0 - cur.p_out.0).hypot(nxt.p_in.1 - cur.p_out.1) > EPS {
            segs.push(Seg2D::Line { start: cur.p_out, end: nxt.p_in });
        }
    }
    if segs.is_empty() {
        return Err(GeomError::DegenerateProfile);
    }
    Ok(segs)
}

fn corner_setback(corner: ProfileCorner, half: f64) -> Result<f64, GeomError> {
    let (name, val, div_tan) = match corner {
        ProfileCorner::Sharp => return Ok(0.0),
        ProfileCorner::Fillet { radius_m } => ("radius_m", radius_m, true),
        ProfileCorner::Chamfer { dist_m } => ("dist_m", dist_m, false),
    };
    if !val.is_finite() {
        return Err(GeomError::NonFiniteValue);
    }
    if val < 0.0 {
        return Err(GeomError::NegativeDimension { name, value: val });
    }
    if val <= EPS {
        return Ok(0.0);
    }
    Ok(if div_tan { val / half.tan() } else { val })
}

fn build_corner(p: (f64, f64), t_eff: f64, spec_opt: Option<CornerSpec>) -> CornerOut {
    let Some(spec) = spec_opt else {
        return CornerOut { seg: None, p_in: p, p_out: p };
    };
    if t_eff <= EPS {
        return CornerOut { seg: None, p_in: p, p_out: p };
    }
    let p_in = (p.0 + spec.u1.0 * t_eff, p.1 + spec.u1.1 * t_eff);
    let p_out = (p.0 + spec.u2.0 * t_eff, p.1 + spec.u2.1 * t_eff);
    let seg = match spec.kind {
        ProfileCorner::Chamfer { .. } => Some(Seg2D::Line { start: p_in, end: p_out }),
        ProfileCorner::Fillet { .. } => {
            let r_eff = t_eff * spec.half.tan();
            let bx = spec.u1.0 + spec.u2.0;
            let by = spec.u1.1 + spec.u2.1;
            let blen = bx.hypot(by);
            if blen <= EPS || r_eff <= EPS {
                return CornerOut { seg: None, p_in: p, p_out: p };
            }
            let d_c = r_eff / spec.half.sin();
            let cx = p.0 + (bx / blen) * d_c;
            let cy = p.1 + (by / blen) * d_c;
            let a0 = (p_in.1 - cy).atan2(p_in.0 - cx);
            let a1 = (p_out.1 - cy).atan2(p_out.0 - cx);
            Some(Seg2D::Arc { center: (cx, cy), radius: r_eff, start_rad: a0, sweep_rad: wrap_angle_pi(a1 - a0) })
        }
        ProfileCorner::Sharp => return CornerOut { seg: None, p_in: p, p_out: p },
    };
    CornerOut { seg, p_in, p_out }
}

fn seg_at(slice: &[Seg2D], i: usize) -> Result<Seg2D, GeomError> {
    slice.get(i).copied().ok_or(GeomError::IndexOverflow)
}

fn f64_at(slice: &[f64], i: usize) -> Result<f64, GeomError> {
    slice.get(i).copied().ok_or(GeomError::IndexOverflow)
}

fn unit_dir2(a: (f64, f64), b: (f64, f64)) -> (f64, f64) {
    let dx = b.0 - a.0;
    let dy = b.1 - a.1;
    let len = dx.hypot(dy);
    if len <= EPS { (1.0, 0.0) } else { (dx / len, dy / len) }
}

fn left_normal(a: (f64, f64), b: (f64, f64)) -> Result<(f64, f64), GeomError> {
    let dx = b.0 - a.0;
    let dy = b.1 - a.1;
    let len = dx.hypot(dy);
    if !len.is_finite() || len <= EPS {
        return Err(GeomError::DegenerateProfile);
    }
    Ok((-dy / len, dx / len))
}

fn tangent_turn_deg(t0: (f64, f64), t1: (f64, f64)) -> f64 {
    (t0.0 * t1.0 + t0.1 * t1.1).clamp(-1.0, 1.0).acos().to_degrees()
}
