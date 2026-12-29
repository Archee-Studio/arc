mod profile;

use std::f64::consts::{PI, TAU};

use self::profile::{extract_extrude, extract_revolve};
use crate::geom::error::GeomError;
use crate::geom::math::Vec3;
use crate::geom::profile::Profile2;

const EPS: f64 = 1e-12;
const ANGLE_EPS: f64 = 1e-9;
const PARALLEL_DOT: f64 = 0.9999;
const PERP_DOT: f64 = 1e-4;
const SIN_SILHOUETTE_EPS: f64 = 1e-6;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CurveKind {
    Outline,
    Crease,
    Silhouette,
    CenterAxis,
    SmoothTangent,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Curve3D {
    Line {
        start: Vec3,
        end: Vec3,
        kind: CurveKind,
    },
    Arc {
        center: Vec3,
        axis: Vec3,
        u_dir: Vec3,
        radius: f64,
        start_rad: f64,
        sweep_rad: f64,
        kind: CurveKind,
    },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ProjectedCurve2D {
    Line2D {
        start: (f64, f64),
        end: (f64, f64),
        kind: CurveKind,
    },
    Arc2D {
        center: (f64, f64),
        radius: f64,
        start_rad: f64,
        sweep_rad: f64,
        kind: CurveKind,
    },
    Ellipse2D {
        center: (f64, f64),
        semi_major: f64,
        semi_minor: f64,
        major_angle_rad: f64,
        start_rad: f64,
        sweep_rad: f64,
        kind: CurveKind,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum AnalyticSolid {
    Cylinder {
        center: Vec3,
        axis: Vec3,
        radius: f64,
        height: f64,
    },
    Tube {
        center: Vec3,
        axis: Vec3,
        outer_r: f64,
        inner_r: f64,
        height: f64,
    },
    Cone {
        center: Vec3,
        axis: Vec3,
        r_bottom: f64,
        r_top: f64,
        height: f64,
    },
    ExtrudeProfile {
        profile: Profile2,
        depth: f64,
        draft_deg: f64,
    },
    RevolveProfile {
        profile: Profile2,
        sweep_rad: f64,
    },
}

pub fn extract_analytic_curves(
    solid: &AnalyticSolid,
    view_dir: Vec3,
    suppress_smooth_deg: f64,
) -> Result<Vec<Curve3D>, GeomError> {
    if !suppress_smooth_deg.is_finite() || suppress_smooth_deg < 0.0 {
        return Err(GeomError::InvalidAngle { name: "suppress_smooth_deg", value: suppress_smooth_deg });
    }
    let v_dir = view_dir.try_normalize()?;
    match solid {
        AnalyticSolid::Cylinder { center, axis, radius, height } => {
            extract_cylinder(*center, *axis, *radius, *height, v_dir)
        }
        AnalyticSolid::Tube { center, axis, outer_r, inner_r, height } => {
            extract_tube(*center, *axis, *outer_r, *inner_r, *height, v_dir)
        }
        AnalyticSolid::Cone { center, axis, r_bottom, r_top, height } => {
            extract_cone(*center, *axis, *r_bottom, *r_top, *height, v_dir)
        }
        AnalyticSolid::ExtrudeProfile { profile, depth, draft_deg } => {
            extract_extrude(profile, *depth, *draft_deg, suppress_smooth_deg)
        }
        AnalyticSolid::RevolveProfile { profile, sweep_rad } => {
            extract_revolve(profile, *sweep_rad, v_dir, suppress_smooth_deg)
        }
    }
}

fn circle_curve(center: Vec3, axis: Vec3, u_dir: Vec3, radius: f64) -> Curve3D {
    Curve3D::Arc {
        center,
        axis,
        u_dir,
        radius,
        start_rad: 0.0,
        sweep_rad: TAU,
        kind: CurveKind::Outline,
    }
}

fn extract_cylinder(
    center: Vec3,
    axis: Vec3,
    radius: f64,
    height: f64,
    v_dir: Vec3,
) -> Result<Vec<Curve3D>, GeomError> {
    if !center.is_finite() {
        return Err(GeomError::NonFiniteValue);
    }
    if !radius.is_finite() || radius <= 0.0 {
        return Err(GeomError::NonPositiveDimension { name: "radius", value: radius });
    }
    if !height.is_finite() || height <= 0.0 {
        return Err(GeomError::NonPositiveDimension { name: "height", value: height });
    }
    let ax = axis.try_normalize()?;
    let (u_dir, _) = Vec3::orthonormal_basis(ax)?;
    let top = center + ax.scale(height);
    let mut out = Vec::with_capacity(5);
    out.push(circle_curve(center, ax, u_dir, radius));
    out.push(circle_curve(top, ax, u_dir, radius));
    out.push(Curve3D::Line { start: center, end: top, kind: CurveKind::CenterAxis });
    push_cyl_silhouettes(&mut out, center, top, ax, radius, v_dir);
    Ok(out)
}

fn extract_tube(
    center: Vec3,
    axis: Vec3,
    outer_r: f64,
    inner_r: f64,
    height: f64,
    v_dir: Vec3,
) -> Result<Vec<Curve3D>, GeomError> {
    if !center.is_finite() {
        return Err(GeomError::NonFiniteValue);
    }
    if !outer_r.is_finite() || !inner_r.is_finite() || inner_r <= 0.0 || inner_r >= outer_r {
        return Err(GeomError::InvalidTubeRadii { inner: inner_r, outer: outer_r });
    }
    if !height.is_finite() || height <= 0.0 {
        return Err(GeomError::NonPositiveDimension { name: "height", value: height });
    }
    let ax = axis.try_normalize()?;
    let (u_dir, _) = Vec3::orthonormal_basis(ax)?;
    let top = center + ax.scale(height);
    let mut out = Vec::with_capacity(7);
    out.push(circle_curve(center, ax, u_dir, outer_r));
    out.push(circle_curve(top, ax, u_dir, outer_r));
    out.push(circle_curve(center, ax, u_dir, inner_r));
    out.push(circle_curve(top, ax, u_dir, inner_r));
    out.push(Curve3D::Line { start: center, end: top, kind: CurveKind::CenterAxis });
    push_cyl_silhouettes(&mut out, center, top, ax, outer_r, v_dir);
    Ok(out)
}

fn push_cyl_silhouettes(
    out: &mut Vec<Curve3D>,
    base: Vec3,
    top: Vec3,
    axis: Vec3,
    radius: f64,
    v_dir: Vec3,
) {
    let cross = v_dir.cross(axis);
    let s = cross.norm();
    if s > SIN_SILHOUETTE_EPS {
        let perp = cross.scale(radius / s);
        out.push(Curve3D::Line { start: base + perp, end: top + perp, kind: CurveKind::Silhouette });
        out.push(Curve3D::Line { start: base - perp, end: top - perp, kind: CurveKind::Silhouette });
    }
}

fn extract_cone(
    center: Vec3,
    axis: Vec3,
    r_bottom: f64,
    r_top: f64,
    height: f64,
    v_dir: Vec3,
) -> Result<Vec<Curve3D>, GeomError> {
    if !center.is_finite() {
        return Err(GeomError::NonFiniteValue);
    }
    if !r_bottom.is_finite() || !r_top.is_finite() || r_bottom < 0.0 || r_top < 0.0 || (r_bottom <= EPS && r_top <= EPS) {
        return Err(GeomError::InvalidFrustumRadii { base: r_bottom, top: r_top });
    }
    if !height.is_finite() || height <= 0.0 {
        return Err(GeomError::NonPositiveDimension { name: "height", value: height });
    }
    let ax = axis.try_normalize()?;
    let (u_dir, _) = Vec3::orthonormal_basis(ax)?;
    let top = center + ax.scale(height);
    let mut out = Vec::with_capacity(5);
    if r_bottom > EPS {
        out.push(circle_curve(center, ax, u_dir, r_bottom));
    }
    if r_top > EPS {
        out.push(circle_curve(top, ax, u_dir, r_top));
    }
    out.push(Curve3D::Line { start: center, end: top, kind: CurveKind::CenterAxis });
    let cross = v_dir.cross(ax);
    let sin_t = cross.norm();
    if sin_t > SIN_SILHOUETTE_EPS {
        let perp = cross.scale(1.0 / sin_t);
        let v_dot_a = v_dir.dot(ax);
        let w = (v_dir - ax.scale(v_dot_a)).scale(1.0 / sin_t);
        let q = -v_dot_a * (r_bottom - r_top) / (height * sin_t);
        if q.abs() < 1.0 {
            let side = (1.0 - q * q).max(0.0).sqrt();
            let n1 = w.scale(q) + perp.scale(side);
            let n2 = w.scale(q) - perp.scale(side);
            out.push(Curve3D::Line { start: center + n1.scale(r_bottom), end: top + n1.scale(r_top), kind: CurveKind::Silhouette });
            out.push(Curve3D::Line { start: center + n2.scale(r_bottom), end: top + n2.scale(r_top), kind: CurveKind::Silhouette });
        }
    }
    Ok(out)
}

struct ViewBasis {
    u: Vec3,
    v: Vec3,
    n: Vec3,
}

struct ArcSpec {
    center: Vec3,
    axis: Vec3,
    u_dir: Vec3,
    radius: f64,
    start_rad: f64,
    sweep_rad: f64,
    kind: CurveKind,
}

#[must_use]
pub fn project_curve_ortho(
    curve: &Curve3D,
    u_axis: Vec3,
    v_axis: Vec3,
    view_dir: Vec3,
) -> ProjectedCurve2D {
    let basis = ViewBasis {
        u: u_axis.try_normalize().unwrap_or(Vec3::UNIT_X),
        v: v_axis.try_normalize().unwrap_or(Vec3::UNIT_Y),
        n: view_dir.try_normalize().unwrap_or(Vec3::UNIT_Z),
    };
    match *curve {
        Curve3D::Line { start, end, kind } => ProjectedCurve2D::Line2D {
            start: (start.dot(basis.u), start.dot(basis.v)),
            end: (end.dot(basis.u), end.dot(basis.v)),
            kind,
        },
        Curve3D::Arc { center, axis, u_dir, radius, start_rad, sweep_rad, kind } => {
            project_arc_ortho(
                ArcSpec { center, axis, u_dir, radius, start_rad, sweep_rad, kind },
                basis,
            )
        }
    }
}

fn project_arc_ortho(arc: ArcSpec, basis: ViewBasis) -> ProjectedCurve2D {
    let ArcSpec { center, axis, u_dir, radius, start_rad, sweep_rad, kind } = arc;
    let ViewBasis { u, v, n } = basis;
    let ax = axis.try_normalize().unwrap_or(Vec3::UNIT_Z);
    let ax_u = u_dir.try_normalize().unwrap_or(Vec3::UNIT_X);
    let ax_v = ax.cross(ax_u);
    let c2 = (center.dot(u), center.dot(v));
    let cos_phi = ax.dot(n).abs();
    let is_full = (sweep_rad.abs() - TAU).abs() <= ANGLE_EPS;

    if cos_phi > PARALLEL_DOT {
        if is_full {
            return ProjectedCurve2D::Arc2D { center: c2, radius, start_rad: 0.0, sweep_rad: TAU, kind };
        }
        let (s0, c0) = start_rad.sin_cos();
        let u0 = ax_u.dot(u) * c0 + ax_v.dot(u) * s0;
        let v0 = ax_u.dot(v) * c0 + ax_v.dot(v) * s0;
        let det = ax_u.dot(u) * ax_v.dot(v) - ax_u.dot(v) * ax_v.dot(u);
        let sweep = if det < 0.0 { -sweep_rad } else { sweep_rad };
        return ProjectedCurve2D::Arc2D { center: c2, radius, start_rad: v0.atan2(u0), sweep_rad: sweep, kind };
    }

    let a2 = (radius * ax_u.dot(u), radius * ax_u.dot(v));
    let b2 = (radius * ax_v.dot(u), radius * ax_v.dot(v));
    if cos_phi < PERP_DOT {
        let len_a = a2.0.hypot(a2.1);
        let len_b = b2.0.hypot(b2.1);
        let dir_2d = if len_a >= len_b && len_a > EPS {
            (a2.0 / len_a, a2.1 / len_a)
        } else if len_b > EPS {
            (b2.0 / len_b, b2.1 / len_b)
        } else {
            (1.0, 0.0)
        };
        let (s_min, s_max) = if is_full {
            (-radius, radius)
        } else {
            arc_extrema(a2.0 * dir_2d.0 + a2.1 * dir_2d.1, b2.0 * dir_2d.0 + b2.1 * dir_2d.1, start_rad, sweep_rad)
        };
        return ProjectedCurve2D::Line2D {
            start: (c2.0 + dir_2d.0 * s_min, c2.1 + dir_2d.1 * s_min),
            end: (c2.0 + dir_2d.0 * s_max, c2.1 + dir_2d.1 * s_max),
            kind,
        };
    }

    let m00 = a2.0 * a2.0 + b2.0 * b2.0;
    let m11 = a2.1 * a2.1 + b2.1 * b2.1;
    let m01 = a2.0 * a2.1 + b2.0 * b2.1;
    let trace = m00 + m11;
    let diff = m00 - m11;
    let disc = diff.hypot(2.0 * m01);
    let semi_major = (0.5 * (trace + disc)).max(0.0).sqrt();
    let semi_minor = (0.5 * (trace - disc)).max(0.0).sqrt();
    let major_angle_rad = 0.5 * (2.0 * m01).atan2(diff);
    if is_full || semi_minor <= EPS {
        return ProjectedCurve2D::Ellipse2D {
            center: c2,
            semi_major,
            semi_minor,
            major_angle_rad,
            start_rad: 0.0,
            sweep_rad: TAU,
            kind,
        };
    }
    let (sm, cm) = major_angle_rad.sin_cos();
    let e0 = ellipse_param(a2, b2, (cm, sm), (-sm, cm), semi_major, semi_minor, start_rad);
    let e1 = ellipse_param(a2, b2, (cm, sm), (-sm, cm), semi_major, semi_minor, start_rad + sweep_rad);
    let cross = a2.0 * b2.1 - a2.1 * b2.0;
    let desired_pos = (cross >= 0.0) == (sweep_rad >= 0.0);
    let mut delta = wrap_angle_pi(e1 - e0);
    if desired_pos && delta < 0.0 {
        delta += TAU;
    } else if !desired_pos && delta > 0.0 {
        delta -= TAU;
    }
    ProjectedCurve2D::Ellipse2D {
        center: c2,
        semi_major,
        semi_minor,
        major_angle_rad,
        start_rad: e0,
        sweep_rad: delta,
        kind,
    }
}

fn ellipse_param(
    a2: (f64, f64),
    b2: (f64, f64),
    e_maj: (f64, f64),
    e_min: (f64, f64),
    semi_major: f64,
    semi_minor: f64,
    t: f64,
) -> f64 {
    let (s, c) = t.sin_cos();
    let px = a2.0 * c + b2.0 * s;
    let py = a2.1 * c + b2.1 * s;
    let lx = (px * e_maj.0 + py * e_maj.1) / semi_major.max(EPS);
    let ly = (px * e_min.0 + py * e_min.1) / semi_minor.max(EPS);
    ly.atan2(lx)
}

fn arc_extrema(pa: f64, pb: f64, start_rad: f64, sweep_rad: f64) -> (f64, f64) {
    let eval = |t: f64| -> f64 {
        let (s, c) = t.sin_cos();
        pa * c + pb * s
    };
    let t_end = start_rad + sweep_rad;
    let t_lo = start_rad.min(t_end);
    let t_hi = start_rad.max(t_end);
    let mut mn = eval(start_rad).min(eval(t_end));
    let mut mx = eval(start_rad).max(eval(t_end));
    let base = pb.atan2(pa);
    for k in -4_i32..=4_i32 {
        let cand = base + f64::from(k) * PI;
        if cand >= t_lo && cand <= t_hi {
            let val = eval(cand);
            mn = mn.min(val);
            mx = mx.max(val);
        }
    }
    (mn, mx)
}

pub(crate) fn wrap_angle_pi(mut a: f64) -> f64 {
    while a > PI {
        a -= TAU;
    }
    while a < -PI {
        a += TAU;
    }
    a
}
