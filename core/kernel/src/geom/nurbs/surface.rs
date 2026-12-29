use crate::geom::error::GeomError;
use crate::geom::math::Vec3;
use super::basis::{
    basis_funs, clamp_to_domain, ders_basis_funs, find_span, knot_domain, usize_to_f64,
    usize_to_u32, validate_knots,
};
use crate::geom::prim::solid_mesh::SolidTriSurface;
use crate::geom::topo::TopoId;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SurfaceDomain {
    pub u: (f64, f64),
    pub v: (f64, f64),
}

#[derive(Debug, Clone, PartialEq)]
pub struct NurbsSurface {
    pub degree_u: usize,
    pub degree_v: usize,
    pub rows: usize,
    pub cols: usize,
    pub control_points: Vec<Vec3>,
    pub weights: Vec<f64>,
    pub knots_u: Vec<f64>,
    pub knots_v: Vec<f64>,
}

impl NurbsSurface {
    pub fn from_grid(
        degrees: (usize, usize),
        dims: (usize, usize),
        control_points: Vec<Vec3>,
        weights: Vec<f64>,
        knots_u: Vec<f64>,
        knots_v: Vec<f64>,
    ) -> Result<Self, GeomError> {
        let surf = Self {
            degree_u: degrees.0,
            degree_v: degrees.1,
            rows: dims.0,
            cols: dims.1,
            control_points,
            weights,
            knots_u,
            knots_v,
        };
        surf.validate()?;
        Ok(surf)
    }

    pub fn validate(&self) -> Result<(), GeomError> {
        if self.rows == 0 || self.degree_u >= self.rows {
            return Err(GeomError::InvalidGeometry {
                detail: "surface requires rows > degree_u",
            });
        }
        if self.cols == 0 || self.degree_v >= self.cols {
            return Err(GeomError::InvalidGeometry {
                detail: "surface requires cols > degree_v",
            });
        }
        let expected_pts = self.rows.checked_mul(self.cols).ok_or(GeomError::IndexOverflow)?;
        if self.control_points.len() != expected_pts {
            return Err(GeomError::InvalidGeometry {
                detail: "surface control points length must equal rows * cols",
            });
        }
        if self.weights.len() != expected_pts {
            return Err(GeomError::InvalidGeometry {
                detail: "surface weights length must equal rows * cols",
            });
        }
        let expected_ku = self
            .rows
            .checked_add(self.degree_u)
            .and_then(|v| v.checked_add(1))
            .ok_or(GeomError::IndexOverflow)?;
        let expected_kv = self
            .cols
            .checked_add(self.degree_v)
            .and_then(|v| v.checked_add(1))
            .ok_or(GeomError::IndexOverflow)?;
        if self.knots_u.len() != expected_ku || self.knots_v.len() != expected_kv {
            return Err(GeomError::InvalidGeometry {
                detail: "surface knot vector length mismatch",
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
                    detail: "surface weights must be finite and positive",
                });
            }
        }
        validate_knots(&self.knots_u, self.rows, self.degree_u)?;
        validate_knots(&self.knots_v, self.cols, self.degree_v)?;
        Ok(())
    }

    pub fn domain(&self) -> Result<SurfaceDomain, GeomError> {
        self.validate()?;
        let u = knot_domain(&self.knots_u, self.rows, self.degree_u)?;
        let v = knot_domain(&self.knots_v, self.cols, self.degree_v)?;
        Ok(SurfaceDomain { u, v })
    }

    pub fn eval_surface(&self, u: f64, v: f64) -> Result<Vec3, GeomError> {
        self.validate()?;
        self.eval_surface_unchecked(u, v)
    }

    fn eval_surface_unchecked(&self, u: f64, v: f64) -> Result<Vec3, GeomError> {
        let uc = clamp_to_domain(u, &self.knots_u, self.rows, self.degree_u)?;
        let vc = clamp_to_domain(v, &self.knots_v, self.cols, self.degree_v)?;
        let span_u = find_span(self.rows, self.degree_u, &self.knots_u, uc)?;
        let span_v = find_span(self.cols, self.degree_v, &self.knots_v, vc)?;
        let bu = basis_funs(span_u, uc, self.degree_u, &self.knots_u)?;
        let bv = basis_funs(span_v, vc, self.degree_v, &self.knots_v)?;
        let r_start = span_u.checked_sub(self.degree_u).ok_or(GeomError::IndexOverflow)?;
        let c_start = span_v.checked_sub(self.degree_v).ok_or(GeomError::IndexOverflow)?;
        let mut max_w = 0.0_f64;
        for i in 0..=self.degree_u {
            let r = r_start.checked_add(i).ok_or(GeomError::IndexOverflow)?;
            for j in 0..=self.degree_v {
                let c = c_start.checked_add(j).ok_or(GeomError::IndexOverflow)?;
                let idx = r
                    .checked_mul(self.cols)
                    .and_then(|v_idx| v_idx.checked_add(c))
                    .ok_or(GeomError::IndexOverflow)?;
                let w = self.weights.get(idx).copied().ok_or(GeomError::IndexOverflow)?;
                if w > max_w {
                    max_w = w;
                }
            }
        }
        if !max_w.is_finite() || max_w <= 0.0 {
            return Err(GeomError::InvalidGeometry {
                detail: "rational surface denominator is degenerate",
            });
        }
        let mut numer = Vec3::ZERO;
        let mut denom = 0.0_f64;
        for (i, &nu_val) in bu.iter().enumerate() {
            let r = r_start.checked_add(i).ok_or(GeomError::IndexOverflow)?;
            for (j, &nv_val) in bv.iter().enumerate() {
                let c = c_start.checked_add(j).ok_or(GeomError::IndexOverflow)?;
                let idx = r
                    .checked_mul(self.cols)
                    .and_then(|v_idx| v_idx.checked_add(c))
                    .ok_or(GeomError::IndexOverflow)?;
                let pt = self.control_points.get(idx).copied().ok_or(GeomError::IndexOverflow)?;
                let w = self.weights.get(idx).copied().ok_or(GeomError::IndexOverflow)? / max_w;
                let b = nu_val * nv_val * w;
                numer = numer + pt.scale(b);
                denom += b;
            }
        }
        if !denom.is_finite() || denom <= 0.0 {
            return Err(GeomError::InvalidGeometry {
                detail: "rational surface denominator is degenerate",
            });
        }
        let pos = Vec3::new(numer.x / denom, numer.y / denom, numer.z / denom);
        if !pos.is_finite() {
            return Err(GeomError::NonFiniteValue);
        }
        Ok(pos)
    }

    pub fn eval_surface_derivatives(&self, u: f64, v: f64) -> Result<(Vec3, Vec3, Vec3), GeomError> {
        self.validate()?;
        self.eval_surface_derivatives_unchecked(u, v)
    }

    fn eval_surface_derivatives_unchecked(
        &self,
        u: f64,
        v: f64,
    ) -> Result<(Vec3, Vec3, Vec3), GeomError> {
        let uc = clamp_to_domain(u, &self.knots_u, self.rows, self.degree_u)?;
        let vc = clamp_to_domain(v, &self.knots_v, self.cols, self.degree_v)?;
        let span_u = find_span(self.rows, self.degree_u, &self.knots_u, uc)?;
        let span_v = find_span(self.cols, self.degree_v, &self.knots_v, vc)?;
        let du_all = ders_basis_funs(span_u, uc, self.degree_u, 1, &self.knots_u)?;
        let dv_all = ders_basis_funs(span_v, vc, self.degree_v, 1, &self.knots_v)?;
        let bu0 = du_all.first().ok_or(GeomError::IndexOverflow)?;
        let bu1 = du_all.get(1).ok_or(GeomError::IndexOverflow)?;
        let bv0 = dv_all.first().ok_or(GeomError::IndexOverflow)?;
        let bv1 = dv_all.get(1).ok_or(GeomError::IndexOverflow)?;
        let r_start = span_u.checked_sub(self.degree_u).ok_or(GeomError::IndexOverflow)?;
        let c_start = span_v.checked_sub(self.degree_v).ok_or(GeomError::IndexOverflow)?;

        let mut max_w = 0.0_f64;
        for i in 0..=self.degree_u {
            let r = r_start.checked_add(i).ok_or(GeomError::IndexOverflow)?;
            for j in 0..=self.degree_v {
                let c = c_start.checked_add(j).ok_or(GeomError::IndexOverflow)?;
                let idx = r
                    .checked_mul(self.cols)
                    .and_then(|v_idx| v_idx.checked_add(c))
                    .ok_or(GeomError::IndexOverflow)?;
                let w = self.weights.get(idx).copied().ok_or(GeomError::IndexOverflow)?;
                if w > max_w {
                    max_w = w;
                }
            }
        }
        if !max_w.is_finite() || max_w <= 0.0 {
            return Err(GeomError::InvalidGeometry {
                detail: "rational surface denominator is degenerate",
            });
        }

        let mut a = Vec3::ZERO;
        let mut au = Vec3::ZERO;
        let mut av = Vec3::ZERO;
        let mut w_sum = 0.0_f64;
        let mut wu_sum = 0.0_f64;
        let mut wv_sum = 0.0_f64;

        for i in 0..=self.degree_u {
            let r = r_start.checked_add(i).ok_or(GeomError::IndexOverflow)?;
            let nu0 = bu0.get(i).copied().ok_or(GeomError::IndexOverflow)?;
            let nu1 = bu1.get(i).copied().ok_or(GeomError::IndexOverflow)?;
            for j in 0..=self.degree_v {
                let c = c_start.checked_add(j).ok_or(GeomError::IndexOverflow)?;
                let nv0 = bv0.get(j).copied().ok_or(GeomError::IndexOverflow)?;
                let nv1 = bv1.get(j).copied().ok_or(GeomError::IndexOverflow)?;
                let idx = r
                    .checked_mul(self.cols)
                    .and_then(|v_idx| v_idx.checked_add(c))
                    .ok_or(GeomError::IndexOverflow)?;
                let pt = self.control_points.get(idx).copied().ok_or(GeomError::IndexOverflow)?;
                let w = self.weights.get(idx).copied().ok_or(GeomError::IndexOverflow)? / max_w;
                let b00 = nu0 * nv0 * w;
                let b10 = nu1 * nv0 * w;
                let b01 = nu0 * nv1 * w;
                a = a + pt.scale(b00);
                au = au + pt.scale(b10);
                av = av + pt.scale(b01);
                w_sum += b00;
                wu_sum += b10;
                wv_sum += b01;
            }
        }
        if !w_sum.is_finite() || w_sum <= 0.0 {
            return Err(GeomError::InvalidGeometry {
                detail: "rational surface denominator is degenerate",
            });
        }
        let pos = Vec3::new(a.x / w_sum, a.y / w_sum, a.z / w_sum);
        let su_num = au - pos.scale(wu_sum);
        let sv_num = av - pos.scale(wv_sum);
        let su = Vec3::new(su_num.x / w_sum, su_num.y / w_sum, su_num.z / w_sum);
        let sv = Vec3::new(sv_num.x / w_sum, sv_num.y / w_sum, sv_num.z / w_sum);
        if !pos.is_finite() || !su.is_finite() || !sv.is_finite() {
            return Err(GeomError::NonFiniteValue);
        }
        Ok((pos, su, sv))
    }

    pub fn eval_surface_normal(&self, u: f64, v: f64) -> Result<Vec3, GeomError> {
        let (_, su, sv) = self.eval_surface_derivatives(u, v)?;
        su.cross(sv).try_normalize()
    }

    pub fn sample_surface_grid(&self, nu: usize, nv: usize) -> Result<Vec<Vec3>, GeomError> {
        if nu < 2 {
            return Err(GeomError::InvalidSegmentCount { name: "nu", value: nu });
        }
        if nv < 2 {
            return Err(GeomError::InvalidSegmentCount { name: "nv", value: nv });
        }
        let dom = self.domain()?;
        let (u_min, u_max) = dom.u;
        let (v_min, v_max) = dom.v;
        let total = nu.checked_mul(nv).ok_or(GeomError::IndexOverflow)?;
        let du = usize_to_f64(nu - 1)?;
        let dv = usize_to_f64(nv - 1)?;
        let mut grid = Vec::with_capacity(total);
        for i in 0..nu {
            let u = u_min + (u_max - u_min) * (usize_to_f64(i)? / du);
            for j in 0..nv {
                let v = v_min + (v_max - v_min) * (usize_to_f64(j)? / dv);
                grid.push(self.eval_surface_unchecked(u, v)?);
            }
        }
        Ok(grid)
    }

    pub fn tessellate_to_solid_surface(
        &self,
        nu: usize,
        nv: usize,
        face_topo: TopoId,
    ) -> Result<SolidTriSurface, GeomError> {
        if nu < 2 {
            return Err(GeomError::InvalidSegmentCount { name: "nu", value: nu });
        }
        if nv < 2 {
            return Err(GeomError::InvalidSegmentCount { name: "nv", value: nv });
        }
        let dom = self.domain()?;
        let (u_min, u_max) = dom.u;
        let (v_min, v_max) = dom.v;
        let total = nu.checked_mul(nv).ok_or(GeomError::IndexOverflow)?;
        let du = usize_to_f64(nu - 1)?;
        let dv = usize_to_f64(nv - 1)?;
        let mut positions = Vec::with_capacity(total);
        let mut normals = Vec::with_capacity(total);
        for i in 0..nu {
            let u = u_min + (u_max - u_min) * (usize_to_f64(i)? / du);
            for j in 0..nv {
                let v = v_min + (v_max - v_min) * (usize_to_f64(j)? / dv);
                let (pos, su, sv) = self.eval_surface_derivatives_unchecked(u, v)?;
                positions.push(pos);
                normals.push(su.cross(sv).try_normalize()?);
            }
        }
        let tri_count = (nu - 1)
            .checked_mul(nv - 1)
            .and_then(|v| v.checked_mul(2))
            .ok_or(GeomError::IndexOverflow)?;
        let mut triangles = Vec::with_capacity(tri_count);
        for i in 0..(nu - 1) {
            for j in 0..(nv - 1) {
                let i00 = usize_to_u32(i * nv + j)?;
                let i10 = usize_to_u32((i + 1) * nv + j)?;
                let i01 = usize_to_u32(i * nv + (j + 1))?;
                let i11 = usize_to_u32((i + 1) * nv + (j + 1))?;
                triangles.push([i00, i10, i01]);
                triangles.push([i10, i11, i01]);
            }
        }
        SolidTriSurface::build_with_normals(
            positions,
            normals,
            triangles,
            vec![face_topo; tri_count],
        )
    }
}
