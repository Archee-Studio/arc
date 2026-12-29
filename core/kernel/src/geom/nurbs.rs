mod basis;
mod surface;

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use crate::geom::error::GeomError;
use crate::geom::math::Vec3;
use self::basis::{
    basis_funs, clamp_to_domain, ders_basis_funs, find_span, knot_domain, usize_to_f64,
    validate_knots, EPS,
};

pub use self::surface::{NurbsSurface, SurfaceDomain};

const ORTHO_EPS: f64 = 1e-9;
const ANGLE_EPS: f64 = 1e-9;

#[derive(Debug, Clone, PartialEq)]
pub struct NurbsCurve {
    pub degree: usize,
    pub control_points: Vec<Vec3>,
    pub weights: Vec<f64>,
    pub knots: Vec<f64>,
}

impl NurbsCurve {
    pub fn new(
        degree: usize,
        control_points: Vec<Vec3>,
        weights: Vec<f64>,
        knots: Vec<f64>,
    ) -> Result<Self, GeomError> {
        let curve = Self { degree, control_points, weights, knots };
        curve.validate()?;
        Ok(curve)
    }

    pub fn validate(&self) -> Result<(), GeomError> {
        let n_ctrl = self.control_points.len();
        if n_ctrl == 0 || self.degree >= n_ctrl {
            return Err(GeomError::InvalidGeometry {
                detail: "curve requires control_points.len() > degree",
            });
        }
        if self.weights.len() != n_ctrl {
            return Err(GeomError::InvalidGeometry {
                detail: "curve weights length must match control points length",
            });
        }
        let expected_knots = n_ctrl
            .checked_add(self.degree)
            .and_then(|v| v.checked_add(1))
            .ok_or(GeomError::IndexOverflow)?;
        if self.knots.len() != expected_knots {
            return Err(GeomError::InvalidGeometry {
                detail: "curve knots length must equal control_points.len() + degree + 1",
            });
        }
        for pt in &self.control_points {
            if !pt.is_finite() {
                return Err(GeomError::NonFiniteValue);
            }
        }
        for &w in &self.weights {
            if !w.is_finite() || w <= 0.0 {
                return Err(GeomError::InvalidGeometry {
                    detail: "curve weights must be finite and positive",
                });
            }
        }
        validate_knots(&self.knots, n_ctrl, self.degree)?;
        Ok(())
    }

    pub fn domain(&self) -> Result<(f64, f64), GeomError> {
        self.validate()?;
        knot_domain(&self.knots, self.control_points.len(), self.degree)
    }

    pub fn eval_curve(&self, u: f64) -> Result<Vec3, GeomError> {
        self.validate()?;
        let n_ctrl = self.control_points.len();
        let u_clamped = clamp_to_domain(u, &self.knots, n_ctrl, self.degree)?;
        let span = find_span(n_ctrl, self.degree, &self.knots, u_clamped)?;
        let basis = basis_funs(span, u_clamped, self.degree, &self.knots)?;
        let start = span.checked_sub(self.degree).ok_or(GeomError::IndexOverflow)?;
        let mut max_w = 0.0_f64;
        for j in 0..=self.degree {
            let idx = start.checked_add(j).ok_or(GeomError::IndexOverflow)?;
            let w = self.weights.get(idx).copied().ok_or(GeomError::IndexOverflow)?;
            if w > max_w {
                max_w = w;
            }
        }
        if !max_w.is_finite() || max_w <= 0.0 {
            return Err(GeomError::InvalidGeometry {
                detail: "rational curve denominator is degenerate",
            });
        }
        let mut numer = Vec3::ZERO;
        let mut denom = 0.0_f64;
        for (j, &n_val) in basis.iter().enumerate() {
            let idx = start.checked_add(j).ok_or(GeomError::IndexOverflow)?;
            let pt = self.control_points.get(idx).copied().ok_or(GeomError::IndexOverflow)?;
            let w = self.weights.get(idx).copied().ok_or(GeomError::IndexOverflow)?;
            let nw = n_val * (w / max_w);
            numer = numer + pt.scale(nw);
            denom += nw;
        }
        if !denom.is_finite() || denom <= 0.0 {
            return Err(GeomError::InvalidGeometry {
                detail: "rational curve denominator is degenerate",
            });
        }
        let result = Vec3::new(numer.x / denom, numer.y / denom, numer.z / denom);
        if !result.is_finite() {
            return Err(GeomError::NonFiniteValue);
        }
        Ok(result)
    }

    pub fn eval_curve_derivative(&self, u: f64) -> Result<Vec3, GeomError> {
        let (_, deriv) = self.eval_point_and_deriv(u)?;
        Ok(deriv)
    }

    pub fn eval_curve_tangent(&self, u: f64) -> Result<Vec3, GeomError> {
        let (_, deriv) = self.eval_point_and_deriv(u)?;
        deriv.try_normalize()
    }

    pub fn sample_curve(&self, num_points: usize) -> Result<Vec<Vec3>, GeomError> {
        if num_points < 2 {
            return Err(GeomError::InvalidSegmentCount { name: "num_points", value: num_points });
        }
        let (u_min, u_max) = self.domain()?;
        let denom = usize_to_f64(num_points - 1)?;
        let mut out = Vec::with_capacity(num_points);
        for i in 0..num_points {
            let t = usize_to_f64(i)? / denom;
            let u = u_min + (u_max - u_min) * t;
            out.push(self.eval_curve(u)?);
        }
        Ok(out)
    }

    fn eval_point_and_deriv(&self, u: f64) -> Result<(Vec3, Vec3), GeomError> {
        self.validate()?;
        let n_ctrl = self.control_points.len();
        let u_clamped = clamp_to_domain(u, &self.knots, n_ctrl, self.degree)?;
        let span = find_span(n_ctrl, self.degree, &self.knots, u_clamped)?;
        let ders = ders_basis_funs(span, u_clamped, self.degree, 1, &self.knots)?;
        let n0 = ders.first().ok_or(GeomError::IndexOverflow)?;
        let n1 = ders.get(1).ok_or(GeomError::IndexOverflow)?;
        let start = span.checked_sub(self.degree).ok_or(GeomError::IndexOverflow)?;
        let mut max_w = 0.0_f64;
        for j in 0..=self.degree {
            let idx = start.checked_add(j).ok_or(GeomError::IndexOverflow)?;
            let w = self.weights.get(idx).copied().ok_or(GeomError::IndexOverflow)?;
            if w > max_w {
                max_w = w;
            }
        }
        if !max_w.is_finite() || max_w <= 0.0 {
            return Err(GeomError::InvalidGeometry {
                detail: "rational curve denominator is degenerate",
            });
        }
        let mut a0 = Vec3::ZERO;
        let mut a1 = Vec3::ZERO;
        let mut w0 = 0.0_f64;
        let mut w1 = 0.0_f64;
        for j in 0..=self.degree {
            let idx = start.checked_add(j).ok_or(GeomError::IndexOverflow)?;
            let pt = self.control_points.get(idx).copied().ok_or(GeomError::IndexOverflow)?;
            let w = self.weights.get(idx).copied().ok_or(GeomError::IndexOverflow)? / max_w;
            let b0 = n0.get(j).copied().ok_or(GeomError::IndexOverflow)? * w;
            let b1 = n1.get(j).copied().ok_or(GeomError::IndexOverflow)? * w;
            a0 = a0 + pt.scale(b0);
            a1 = a1 + pt.scale(b1);
            w0 += b0;
            w1 += b1;
        }
        if !w0.is_finite() || w0 <= 0.0 {
            return Err(GeomError::InvalidGeometry {
                detail: "rational curve denominator is degenerate",
            });
        }
        let pos = Vec3::new(a0.x / w0, a0.y / w0, a0.z / w0);
        let d_num = a1 - pos.scale(w1);
        let deriv = Vec3::new(d_num.x / w0, d_num.y / w0, d_num.z / w0);
        if !pos.is_finite() || !deriv.is_finite() {
            return Err(GeomError::NonFiniteValue);
        }
        Ok((pos, deriv))
    }
}

pub fn nurbs_circular_arc(
    center: Vec3,
    u_axis: Vec3,
    v_axis: Vec3,
    radius: f64,
    sweep_rad: f64,
) -> Result<NurbsCurve, GeomError> {
    if !center.is_finite() {
        return Err(GeomError::NonFiniteValue);
    }
    if !radius.is_finite() || radius <= 0.0 {
        return Err(GeomError::NonPositiveDimension { name: "radius", value: radius });
    }
    if !sweep_rad.is_finite() || sweep_rad.abs() <= ANGLE_EPS || sweep_rad.abs() > TAU + ANGLE_EPS {
        return Err(GeomError::InvalidAngle { name: "sweep_rad", value: sweep_rad });
    }
    let u = u_axis.try_normalize()?;
    let v = v_axis.try_normalize()?;
    if u.dot(v).abs() > ORTHO_EPS {
        return Err(GeomError::InvalidAxis);
    }

    let abs_sweep = sweep_rad.abs();
    let narcs: usize = if abs_sweep <= FRAC_PI_2 + ANGLE_EPS {
        1
    } else if abs_sweep <= PI + ANGLE_EPS {
        2
    } else if abs_sweep <= 3.0 * FRAC_PI_2 + ANGLE_EPS {
        3
    } else {
        4
    };

    let narcs_f = usize_to_f64(narcs)?;
    let dtheta = sweep_rad / narcs_f;
    let w_mid = (0.5 * dtheta).cos();
    if !w_mid.is_finite() || w_mid <= EPS {
        return Err(GeomError::InvalidAngle { name: "sweep_rad", value: sweep_rad });
    }

    let n_ctrl = 2 * narcs + 1;
    let mut control_points = Vec::with_capacity(n_ctrl);
    let mut weights = Vec::with_capacity(n_ctrl);
    control_points.push(center + u.scale(radius));
    weights.push(1.0);

    let mid_r = radius / w_mid;
    for seg in 0..narcs {
        let seg_f = usize_to_f64(seg)?;
        let (sm, cm) = ((seg_f + 0.5) * dtheta).sin_cos();
        let (se, ce) = ((seg_f + 1.0) * dtheta).sin_cos();
        control_points.push(center + (u.scale(cm) + v.scale(sm)).scale(mid_r));
        weights.push(w_mid);
        control_points.push(center + (u.scale(ce) + v.scale(se)).scale(radius));
        weights.push(1.0);
    }

    let mut knots = Vec::with_capacity(n_ctrl + 3);
    knots.extend_from_slice(&[0.0, 0.0, 0.0]);
    for seg in 1..narcs {
        let k = usize_to_f64(seg)? / narcs_f;
        knots.push(k);
        knots.push(k);
    }
    knots.extend_from_slice(&[1.0, 1.0, 1.0]);

    NurbsCurve::new(2, control_points, weights, knots)
}
