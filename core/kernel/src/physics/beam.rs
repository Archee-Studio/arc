use std::f64::consts::PI;

use serde::{Deserialize, Serialize};

use crate::physics::error::PhysicsError;

const DEFAULT_SAMPLES: usize = 101;
const MIN_SEG_TOL_SCALE: f64 = 1e-9;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BeamSegment {
    pub x_start: f64,
    pub x_end: f64,
    pub area: f64,
    pub i_xx: f64,
    pub i_yy: f64,
    pub j_polar: f64,
}

impl BeamSegment {
    pub fn solid_round(x_start: f64, x_end: f64, diameter: f64) -> Result<Self, PhysicsError> {
        pos("diameter", diameter)?;
        let d2 = diameter * diameter;
        let d4 = d2 * d2;
        Self::custom(x_start, x_end, 0.25 * PI * d2, PI * d4 / 64.0, PI * d4 / 64.0, PI * d4 / 32.0)
    }

    pub fn hollow_round(x_start: f64, x_end: f64, outer_d: f64, inner_d: f64) -> Result<Self, PhysicsError> {
        pos("outer_d", outer_d)?;
        if !inner_d.is_finite() || inner_d < 0.0 || inner_d >= outer_d {
            return Err(err_p("inner_d", inner_d));
        }
        let (do2, di2) = (outer_d * outer_d, inner_d * inner_d);
        let d4 = do2 * do2 - di2 * di2;
        Self::custom(x_start, x_end, 0.25 * PI * (do2 - di2), PI * d4 / 64.0, PI * d4 / 64.0, PI * d4 / 32.0)
    }

    pub fn rectangular(x_start: f64, x_end: f64, width_x: f64, height_y: f64) -> Result<Self, PhysicsError> {
        pos("width_x", width_x)?;
        pos("height_y", height_y)?;
        let (i_xx, i_yy) = (width_x * height_y.powi(3) / 12.0, height_y * width_x.powi(3) / 12.0);
        Self::custom(x_start, x_end, width_x * height_y, i_xx, i_yy, i_xx + i_yy)
    }

    pub fn custom(x_start: f64, x_end: f64, area: f64, i_xx: f64, i_yy: f64, j_polar: f64) -> Result<Self, PhysicsError> {
        if !x_start.is_finite() { return Err(err_nf("segment x_start")); }
        if !x_end.is_finite() || x_end <= x_start { return Err(err_p("segment_x_end", x_end)); }
        pos("area", area)?;
        pos("i_xx", i_xx)?;
        pos("i_yy", i_yy)?;
        pos("j_polar", j_polar)?;
        Ok(Self { x_start, x_end, area, i_xx, i_yy, j_polar })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum BeamSupport {
    Pinned { x: f64 },
    Fixed { x: f64 },
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BeamLoad {
    pub x: f64,
    pub force: [f64; 3],
    pub moment: [f64; 2],
    pub torque: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Beam1D {
    pub length: f64,
    pub youngs_modulus: f64,
    pub shear_modulus: f64,
    pub segments: Vec<BeamSegment>,
    pub supports: Vec<BeamSupport>,
    pub loads: Vec<BeamLoad>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BeamReaction {
    pub x: f64,
    pub force: [f64; 3],
    pub moment: [f64; 2],
    pub torque: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BeamStation {
    pub x: f64,
    pub vx: f64,
    pub vy: f64,
    pub axial: f64,
    pub mx: f64,
    pub my: f64,
    pub m_bend: f64,
    pub torque: f64,
    pub m_td: f64,
    pub deflection_x: f64,
    pub deflection_y: f64,
    pub deflection_mag: f64,
    pub slope_x: f64,
    pub slope_y: f64,
    pub slope_mag: f64,
    pub twist_rad: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BeamSlope {
    pub x: f64,
    pub theta_x: f64,
    pub theta_y: f64,
    pub theta_mag: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BeamSolution {
    pub reactions: Vec<BeamReaction>,
    pub force_residual: f64,
    pub moment_residual: f64,
    pub torque_residual: f64,
    pub critical_stations: Vec<BeamStation>,
    pub stations: Vec<BeamStation>,
    pub support_slopes: Vec<BeamSlope>,
    pub max_bending_moment: f64,
    pub max_m_td: f64,
    pub max_deflection: f64,
    pub max_deflection_x: f64,
    pub max_slope: f64,
    pub total_twist_rad: f64,
}

#[derive(Debug, Clone, Copy)]
struct Resultant {
    vx: f64,
    vy: f64,
    axial: f64,
    mx: f64,
    my: f64,
    torque: f64,
}

#[derive(Debug, Clone, Copy)]
struct SpanState {
    x0: f64,
    x1: f64,
    ax: f64,
    bx: f64,
    ay: f64,
    by: f64,
    dtwist_dx: f64,
    theta_x0: f64,
    def_x0: f64,
    theta_y0: f64,
    def_y0: f64,
    twist0: f64,
}

#[derive(Debug, Clone, Copy)]
struct KinConstants {
    c1_x: f64,
    c2_x: f64,
    c1_y: f64,
    c2_y: f64,
    twist_offset: f64,
}

#[derive(Debug, Clone, Copy)]
enum SupportKind {
    Fixed(f64),
    SimplySupported(f64, f64),
}

pub fn min_round_diameter(m_td: f64, sigma_allow: f64) -> Result<f64, PhysicsError> {
    if !m_td.is_finite() { return Err(err_nf("m_td")); }
    pos("sigma_allow", sigma_allow)?;
    Ok((m_td.abs() / (0.1 * sigma_allow)).cbrt())
}

pub fn solve_beam(beam: &Beam1D) -> Result<BeamSolution, PhysicsError> {
    solve_beam_sampled(beam, DEFAULT_SAMPLES)
}

pub fn solve_beam_sampled(beam: &Beam1D, n_samples: usize) -> Result<BeamSolution, PhysicsError> {
    if n_samples < 2 {
        return Err(err_p("n_samples", f64::from(u32::try_from(n_samples).unwrap_or(0))));
    }
    pos("length", beam.length)?;
    pos("youngs_modulus", beam.youngs_modulus)?;
    pos("shear_modulus", beam.shear_modulus)?;

    let tol = MIN_SEG_TOL_SCALE * beam.length.max(1.0);
    let segments = sort_segments(&beam.segments, beam.length, tol)?;
    let kind = classify_supports(&beam.supports, beam.length, tol)?;
    validate_loads(&beam.loads, beam.length, tol)?;

    let reactions = solve_reactions(kind, &beam.loads);
    let (force_residual, moment_residual, torque_residual) = residuals(&beam.loads, &reactions);

    let mut events = beam.loads.clone();
    events.extend(reactions.iter().map(|r| BeamLoad {
        x: r.x,
        force: r.force,
        moment: r.moment,
        torque: r.torque,
    }));

    let breaks = collect_breaks(beam.length, &segments, &events, tol);
    let spans = build_spans(beam, &segments, &events, &breaks, tol)?;
    let kin = solve_constants(kind, &spans, tol)?;

    let mut critical_stations = Vec::with_capacity(breaks.len().saturating_mul(2));
    for &x in &breaks {
        let l = eval_resultant(&events, x, false, tol);
        let k = eval_kin(&spans, kin, x, tol);
        critical_stations.push(make_station(x, l, k));
        let r = eval_resultant(&events, x, true, tol);
        if (r.vx - l.vx).abs() > 0.0
            || (r.vy - l.vy).abs() > 0.0
            || (r.axial - l.axial).abs() > 0.0
            || (r.mx - l.mx).abs() > 0.0
            || (r.my - l.my).abs() > 0.0
            || (r.torque - l.torque).abs() > 0.0
        {
            critical_stations.push(make_station(x, r, k));
        }
    }

    let mut stations = Vec::with_capacity(n_samples);
    let denom = f64::from(u32::try_from(n_samples.saturating_sub(1)).unwrap_or(1));
    for i in 0..n_samples {
        let x = (f64::from(u32::try_from(i).unwrap_or(0)) / denom) * beam.length;
        let res = eval_resultant(&events, x, i == 0 || i + 1 < n_samples, tol);
        stations.push(make_station(x, res, eval_kin(&spans, kin, x, tol)));
    }

    let slope_at = |x: f64| {
        let (_, _, sx, sy, _) = eval_kin(&spans, kin, x, tol);
        BeamSlope { x, theta_x: sx, theta_y: sy, theta_mag: sx.hypot(sy) }
    };
    let support_slopes = match kind {
        SupportKind::Fixed(xf) => vec![slope_at(xf)],
        SupportKind::SimplySupported(xa, xb) => vec![slope_at(xa), slope_at(xb)],
    };

    let mut max_bending_moment = 0.0_f64;
    let mut max_m_td = 0.0_f64;
    for st in &critical_stations {
        max_bending_moment = max_bending_moment.max(st.m_bend);
        max_m_td = max_m_td.max(st.m_td);
    }

    let mut max_deflection = 0.0_f64;
    let mut max_deflection_x = 0.0_f64;
    let mut max_slope = 0.0_f64;
    for st in critical_stations.iter().chain(stations.iter()) {
        if st.deflection_mag > max_deflection {
            max_deflection = st.deflection_mag;
            max_deflection_x = st.x;
        }
        max_slope = max_slope.max(st.slope_mag);
    }
    for sp in &spans {
        let len = sp.x1 - sp.x0;
        for u in zero_slope_roots(sp.theta_x0 + kin.c1_x, sp.ax, sp.bx, len)
            .into_iter()
            .chain(zero_slope_roots(sp.theta_y0 + kin.c1_y, sp.ay, sp.by, len))
        {
            if u > 0.0 {
                let x = sp.x0 + u;
                let (dx, dy, _, _, _) = eval_kin(&spans, kin, x, tol);
                let d = dx.hypot(dy);
                if d > max_deflection {
                    max_deflection = d;
                    max_deflection_x = x;
                }
            }
        }
    }

    let (min_tw, max_tw) = stations
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), s| (lo.min(s.twist_rad), hi.max(s.twist_rad)));

    Ok(BeamSolution {
        reactions,
        force_residual,
        moment_residual,
        torque_residual,
        critical_stations,
        stations,
        support_slopes,
        max_bending_moment,
        max_m_td,
        max_deflection,
        max_deflection_x,
        max_slope,
        total_twist_rad: if min_tw.is_finite() { max_tw - min_tw } else { 0.0 },
    })
}

fn err_p(name: &'static str, value: f64) -> PhysicsError {
    PhysicsError::InvalidParameter { name, value }
}

fn err_nf(context: &'static str) -> PhysicsError {
    PhysicsError::NonFiniteValue { context }
}

fn pos(name: &'static str, value: f64) -> Result<(), PhysicsError> {
    if !value.is_finite() || value <= 0.0 {
        return Err(err_p(name, value));
    }
    Ok(())
}

fn in_bounds(name: &'static str, x: f64, length: f64, tol: f64) -> Result<(), PhysicsError> {
    if !x.is_finite() || x < -tol || x > length + tol {
        return Err(err_p(name, x));
    }
    Ok(())
}

fn sort_segments(segments: &[BeamSegment], length: f64, tol: f64) -> Result<Vec<BeamSegment>, PhysicsError> {
    if segments.is_empty() {
        return Err(PhysicsError::EmptyModel { context: "beam segments" });
    }
    let mut sorted = Vec::with_capacity(segments.len());
    for s in segments {
        sorted.push(BeamSegment::custom(s.x_start, s.x_end, s.area, s.i_xx, s.i_yy, s.j_polar)?);
    }
    sorted.sort_by(|a, b| a.x_start.total_cmp(&b.x_start));
    let Some(first) = sorted.first() else {
        return Err(PhysicsError::EmptyModel { context: "beam segments" });
    };
    if first.x_start.abs() > tol {
        return Err(err_p("segment_start", first.x_start));
    }
    let mut cursor = first.x_end;
    for s in sorted.iter().skip(1) {
        if (s.x_start - cursor).abs() > tol {
            return Err(err_p("segment_continuity", s.x_start - cursor));
        }
        cursor = s.x_end;
    }
    if (cursor - length).abs() > tol {
        return Err(err_p("segment_end", cursor));
    }
    Ok(sorted)
}

fn classify_supports(supports: &[BeamSupport], length: f64, tol: f64) -> Result<SupportKind, PhysicsError> {
    match supports {
        [BeamSupport::Fixed { x }] => {
            in_bounds("support_x", *x, length, tol)?;
            Ok(SupportKind::Fixed(*x))
        }
        [BeamSupport::Pinned { x: x0 }, BeamSupport::Pinned { x: x1 }] => {
            in_bounds("support_x", *x0, length, tol)?;
            in_bounds("support_x", *x1, length, tol)?;
            let (xa, xb) = if x0 <= x1 { (*x0, *x1) } else { (*x1, *x0) };
            if xb - xa <= tol { return Err(err_p("support_span", xb - xa)); }
            Ok(SupportKind::SimplySupported(xa, xb))
        }
        _ => Err(err_p("support_count", f64::from(u32::try_from(supports.len()).unwrap_or(0)))),
    }
}

fn validate_loads(loads: &[BeamLoad], length: f64, tol: f64) -> Result<(), PhysicsError> {
    for l in loads {
        in_bounds("load_x", l.x, length, tol)?;
        if l.force.iter().any(|v| !v.is_finite()) { return Err(err_nf("load force")); }
        if l.moment.iter().any(|v| !v.is_finite()) { return Err(err_nf("load moment")); }
        if !l.torque.is_finite() { return Err(err_nf("load torque")); }
    }
    Ok(())
}

fn solve_reactions(kind: SupportKind, loads: &[BeamLoad]) -> Vec<BeamReaction> {
    let (mut sfx, mut sfy, mut sfz, mut stz) = (0.0, 0.0, 0.0, 0.0);
    for l in loads {
        sfx += l.force[0];
        sfy += l.force[1];
        sfz += l.force[2];
        stz += l.torque;
    }
    match kind {
        SupportKind::Fixed(xf) => {
            let (mut mx, mut my) = (0.0, 0.0);
            for l in loads {
                mx -= (xf - l.x) * l.force[1] + l.moment[0];
                my += (xf - l.x) * l.force[0] - l.moment[1];
            }
            vec![BeamReaction { x: xf, force: [-sfx, -sfy, -sfz], moment: [mx, my], torque: -stz }]
        }
        SupportKind::SimplySupported(xa, xb) => {
            let span = xb - xa;
            let (mut mxz, mut myz) = (0.0, 0.0);
            for l in loads {
                let arm = l.x - xa;
                mxz += arm * l.force[0] + l.moment[1];
                myz += arm * l.force[1] - l.moment[0];
            }
            let rbx = -mxz / span;
            let rby = -myz / span;
            vec![
                BeamReaction { x: xa, force: [-sfx - rbx, -sfy - rby, -sfz], moment: [0.0, 0.0], torque: -stz },
                BeamReaction { x: xb, force: [rbx, rby, 0.0], moment: [0.0, 0.0], torque: 0.0 },
            ]
        }
    }
}

fn residuals(loads: &[BeamLoad], reactions: &[BeamReaction]) -> (f64, f64, f64) {
    let (mut fx, mut fy, mut fz, mut mx, mut my, mut tz) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    let mut add = |x: f64, f: [f64; 3], m: [f64; 2], t: f64| {
        fx += f[0]; fy += f[1]; fz += f[2];
        mx += -x * f[1] + m[0]; my += x * f[0] + m[1]; tz += t;
    };
    for l in loads { add(l.x, l.force, l.moment, l.torque); }
    for r in reactions { add(r.x, r.force, r.moment, r.torque); }
    ((fx * fx + fy * fy + fz * fz).sqrt(), mx.hypot(my), tz.abs())
}

fn collect_breaks(length: f64, segments: &[BeamSegment], events: &[BeamLoad], tol: f64) -> Vec<f64> {
    let mut raw = vec![0.0, length];
    for s in segments {
        raw.push(s.x_start.clamp(0.0, length));
        raw.push(s.x_end.clamp(0.0, length));
    }
    for ev in events {
        raw.push(ev.x.clamp(0.0, length));
    }
    raw.sort_by(f64::total_cmp);
    let mut out: Vec<f64> = Vec::with_capacity(raw.len());
    for x in raw {
        if out.last().is_none_or(|&prev| x - prev > tol) {
            out.push(x);
        }
    }
    out
}

fn eval_resultant(events: &[BeamLoad], x: f64, include_at_x: bool, tol: f64) -> Resultant {
    let (mut vx, mut vy, mut axial, mut mx, mut my, mut torque) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    for ev in events {
        if ev.x < x - tol || (include_at_x && (ev.x - x).abs() <= tol) {
            let arm = x - ev.x;
            vx += ev.force[0];
            vy += ev.force[1];
            axial -= ev.force[2];
            torque += ev.torque;
            mx += arm * ev.force[1] + ev.moment[0];
            my += arm * ev.force[0] - ev.moment[1];
        }
    }
    Resultant { vx, vy, axial, mx, my, torque }
}

fn build_spans(
    beam: &Beam1D,
    segments: &[BeamSegment],
    events: &[BeamLoad],
    breaks: &[f64],
    tol: f64,
) -> Result<Vec<SpanState>, PhysicsError> {
    let mut spans = Vec::with_capacity(breaks.len().saturating_sub(1));
    let (mut tx, mut dx, mut ty, mut dy, mut tw) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for pair in breaks.windows(2) {
        let (Some(&x0), Some(&x1)) = (pair.first(), pair.get(1)) else { continue };
        let h = x1 - x0;
        if h <= tol {
            continue;
        }
        let x_mid = 0.5 * (x0 + x1);
        let seg = segments
            .iter()
            .find(|s| x_mid >= s.x_start && x_mid <= s.x_end)
            .or_else(|| segments.last())
            .ok_or(PhysicsError::EmptyModel { context: "beam segments" })?;
        let r0 = eval_resultant(events, x0, true, tol);
        let ei_x = beam.youngs_modulus * seg.i_yy;
        let ei_y = beam.youngs_modulus * seg.i_xx;
        let ax = r0.my / ei_x;
        let bx = r0.vx / ei_x;
        let ay = r0.mx / ei_y;
        let by = r0.vy / ei_y;
        let dtwist_dx = r0.torque / (beam.shear_modulus * seg.j_polar);
        spans.push(SpanState {
            x0, x1, ax, bx, ay, by, dtwist_dx,
            theta_x0: tx, def_x0: dx, theta_y0: ty, def_y0: dy, twist0: tw,
        });
        let h2 = h * h;
        let h3 = h2 * h;
        dx += tx * h + 0.5 * ax * h2 + (1.0 / 6.0) * bx * h3;
        tx += ax * h + 0.5 * bx * h2;
        dy += ty * h + 0.5 * ay * h2 + (1.0 / 6.0) * by * h3;
        ty += ay * h + 0.5 * by * h2;
        tw += dtwist_dx * h;
    }
    if spans.is_empty() {
        return Err(PhysicsError::EmptyModel { context: "beam spans" });
    }
    Ok(spans)
}

fn eval_raw(spans: &[SpanState], x: f64, tol: f64) -> (f64, f64, f64, f64, f64) {
    let Some(sp) = spans.iter().find(|s| x >= s.x0 - tol && x <= s.x1 + tol).or_else(|| spans.last()) else {
        return (0.0, 0.0, 0.0, 0.0, 0.0);
    };
    let u = (x - sp.x0).clamp(0.0, sp.x1 - sp.x0);
    let u2 = u * u;
    let u3 = u2 * u;
    (
        sp.def_x0 + sp.theta_x0 * u + 0.5 * sp.ax * u2 + (1.0 / 6.0) * sp.bx * u3,
        sp.def_y0 + sp.theta_y0 * u + 0.5 * sp.ay * u2 + (1.0 / 6.0) * sp.by * u3,
        sp.theta_x0 + sp.ax * u + 0.5 * sp.bx * u2,
        sp.theta_y0 + sp.ay * u + 0.5 * sp.by * u2,
        sp.twist0 + sp.dtwist_dx * u,
    )
}

fn solve_constants(kind: SupportKind, spans: &[SpanState], tol: f64) -> Result<KinConstants, PhysicsError> {
    match kind {
        SupportKind::Fixed(xf) => {
            let (dx, dy, sx, sy, tw) = eval_raw(spans, xf, tol);
            Ok(KinConstants { c1_x: -sx, c2_x: -dx + sx * xf, c1_y: -sy, c2_y: -dy + sy * xf, twist_offset: -tw })
        }
        SupportKind::SimplySupported(xa, xb) => {
            let span = xb - xa;
            if span <= tol { return Err(err_p("support_span", span)); }
            let (dxa, dya, _, _, twa) = eval_raw(spans, xa, tol);
            let (dxb, dyb, _, _, _) = eval_raw(spans, xb, tol);
            let (c1_x, c1_y) = (-(dxb - dxa) / span, -(dyb - dya) / span);
            Ok(KinConstants { c1_x, c2_x: -dxa - c1_x * xa, c1_y, c2_y: -dya - c1_y * xa, twist_offset: -twa })
        }
    }
}

fn eval_kin(spans: &[SpanState], k: KinConstants, x: f64, tol: f64) -> (f64, f64, f64, f64, f64) {
    let (dx0, dy0, sx0, sy0, tw0) = eval_raw(spans, x, tol);
    (dx0 + k.c1_x * x + k.c2_x, dy0 + k.c1_y * x + k.c2_y, sx0 + k.c1_x, sy0 + k.c1_y, tw0 + k.twist_offset)
}

fn zero_slope_roots(c0: f64, a: f64, b: f64, len: f64) -> [f64; 2] {
    let qa = 0.5 * b;
    let mut out = [0.0, 0.0];
    if qa.abs() <= 1e-24 {
        if a.abs() > 1e-24 {
            let u = -c0 / a;
            if u > 0.0 && u < len { out[0] = u; }
        }
        return out;
    }
    let disc = a * a - 4.0 * qa * c0;
    if disc >= 0.0 {
        let root = disc.sqrt();
        let (r1, r2) = ((-a - root) / (2.0 * qa), (-a + root) / (2.0 * qa));
        if r1 > 0.0 && r1 < len { out[0] = r1; }
        if r2 > 0.0 && r2 < len { out[1] = r2; }
    }
    out
}

fn make_station(x: f64, r: Resultant, kin: (f64, f64, f64, f64, f64)) -> BeamStation {
    let (dx, dy, sx, sy, twist_rad) = kin;
    BeamStation {
        x,
        vx: r.vx,
        vy: r.vy,
        axial: r.axial,
        mx: r.mx,
        my: r.my,
        m_bend: r.mx.hypot(r.my),
        torque: r.torque,
        m_td: (r.mx * r.mx + r.my * r.my + 0.75 * r.torque * r.torque).sqrt(),
        deflection_x: dx,
        deflection_y: dy,
        deflection_mag: dx.hypot(dy),
        slope_x: sx,
        slope_y: sy,
        slope_mag: sx.hypot(sy),
        twist_rad,
    }
}
