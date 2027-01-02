use std::f64::consts::TAU;

use arc_kernel::solid::V3;

use crate::mcad::step::curves::{
    basis_funs_into, expand_knots, extract_sub_entity, find_span, parse_f64_list,
};
use crate::mcad::step::parse::{split_top_level_csv, strip_parens};
use crate::mcad::step::read_env::{parse_bool, parse_ref_list, parse_usize_list};

#[derive(Clone)]
pub(crate) struct ParsedBsplineSurface {
    pub(crate) deg_u: usize,
    pub(crate) deg_v: usize,
    pub(crate) cp_rows: Vec<Vec<u64>>,
    pub(crate) weights: Option<Vec<Vec<f64>>>,
    pub(crate) knots_u: Vec<f64>,
    pub(crate) knots_v: Vec<f64>,
    pub(crate) u_closed: bool,
    pub(crate) v_closed: bool,
}

fn parse_ref_grid(raw: &str) -> Option<Vec<Vec<u64>>> {
    let inner = strip_parens(raw)?;
    let mut rows = Vec::new();
    for row_raw in split_top_level_csv(inner).ok()? {
        rows.push(parse_ref_list(&row_raw).ok()?);
    }
    (!rows.is_empty()).then_some(rows)
}

fn parse_f64_grid(raw: &str, ctx: &'static str) -> Option<Vec<Vec<f64>>> {
    let inner = strip_parens(raw)?;
    let mut rows = Vec::new();
    for row_raw in split_top_level_csv(inner).ok()? {
        rows.push(parse_f64_list(&row_raw, ctx)?);
    }
    (!rows.is_empty()).then_some(rows)
}

fn make_clamped_uniform_knots(n: usize, deg: usize) -> Option<Vec<f64>> {
    if n < deg + 1 {
        return None;
    }
    let m = n + deg + 1;
    let spans = n - deg;
    let mut out = Vec::with_capacity(m);
    out.extend(std::iter::repeat_n(0.0, deg + 1));
    for k in 1..spans {
        out.push(f64::from(u32::try_from(k).unwrap_or(1)));
    }
    let end = f64::from(u32::try_from(spans).unwrap_or(1));
    out.extend(std::iter::repeat_n(end, deg + 1));
    Some(out)
}

fn make_uniform_knots(n: usize, deg: usize) -> Option<Vec<f64>> {
    if n < deg + 1 {
        return None;
    }
    let m = n + deg + 1;
    let mut out = Vec::with_capacity(m);
    for k in 0..m {
        out.push(f64::from(u32::try_from(k).unwrap_or(0)));
    }
    Some(out)
}

fn make_bezier_knots(n: usize, deg: usize) -> Option<Vec<f64>> {
    if n != deg + 1 {
        return make_clamped_uniform_knots(n, deg);
    }
    let mut out = Vec::with_capacity(2 * (deg + 1));
    out.extend(std::iter::repeat_n(0.0, deg + 1));
    out.extend(std::iter::repeat_n(1.0, deg + 1));
    Some(out)
}

pub(crate) fn parse_bspline_surface(name: &str, args: &str) -> Option<ParsedBsplineSurface> {
    match name {
        "B_SPLINE_SURFACE_WITH_KNOTS" => {
            let f = split_top_level_csv(args).ok()?;
            let (deg_u, deg_v) = (f.get(1)?.trim().parse().ok()?, f.get(2)?.trim().parse().ok()?);
            let cp_rows = parse_ref_grid(f.get(3)?)?;
            let u_closed = f.get(5).and_then(|s| parse_bool(s)).unwrap_or(false);
            let v_closed = f.get(6).and_then(|s| parse_bool(s)).unwrap_or(false);
            let (um, vm) = (parse_usize_list(f.get(8)?).ok()?, parse_usize_list(f.get(9)?).ok()?);
            let (uk, vk) = (parse_f64_list(f.get(10)?, "step.surf.uk")?, parse_f64_list(f.get(11)?, "step.surf.vk")?);
            Some(ParsedBsplineSurface {
                deg_u, deg_v, cp_rows, weights: None,
                knots_u: expand_knots(&um, &uk)?, knots_v: expand_knots(&vm, &vk)?,
                u_closed, v_closed,
            })
        }
        "QUASI_UNIFORM_SURFACE" | "UNIFORM_SURFACE" | "BEZIER_SURFACE" => {
            let f = split_top_level_csv(args).ok()?;
            let (deg_u, deg_v) = (f.get(1)?.trim().parse().ok()?, f.get(2)?.trim().parse().ok()?);
            let cp_rows = parse_ref_grid(f.get(3)?)?;
            let (nu, nv) = (cp_rows.len(), cp_rows.first().map_or(0, Vec::len));
            let u_closed = f.get(5).and_then(|s| parse_bool(s)).unwrap_or(false);
            let v_closed = f.get(6).and_then(|s| parse_bool(s)).unwrap_or(false);
            let (knots_u, knots_v) = match name {
                "BEZIER_SURFACE" => (make_bezier_knots(nu, deg_u)?, make_bezier_knots(nv, deg_v)?),
                "QUASI_UNIFORM_SURFACE" => (make_clamped_uniform_knots(nu, deg_u)?, make_clamped_uniform_knots(nv, deg_v)?),
                _ => (
                    if u_closed { make_uniform_knots(nu, deg_u)? } else { make_clamped_uniform_knots(nu, deg_u)? },
                    if v_closed { make_uniform_knots(nv, deg_v)? } else { make_clamped_uniform_knots(nv, deg_v)? },
                ),
            };
            Some(ParsedBsplineSurface { deg_u, deg_v, cp_rows, weights: None, knots_u, knots_v, u_closed, v_closed })
        }
        "COMPLEX_INSTANCE" => {
            let bf = split_top_level_csv(extract_sub_entity(args, "B_SPLINE_SURFACE")?).ok()?;
            let (deg_u, deg_v) = (bf.first()?.trim().parse().ok()?, bf.get(1)?.trim().parse().ok()?);
            let cp_rows = parse_ref_grid(bf.get(2)?)?;
            let (nu, nv) = (cp_rows.len(), cp_rows.first().map_or(0, Vec::len));
            let u_closed = bf.get(4).and_then(|s| parse_bool(s)).unwrap_or(false);
            let v_closed = bf.get(5).and_then(|s| parse_bool(s)).unwrap_or(false);
            let (knots_u, knots_v) = if let Some(wk) = extract_sub_entity(args, "B_SPLINE_SURFACE_WITH_KNOTS") {
                let wf = split_top_level_csv(wk).ok()?;
                let (um, vm) = (parse_usize_list(wf.first()?).ok()?, parse_usize_list(wf.get(1)?).ok()?);
                let (uk, vk) = (parse_f64_list(wf.get(2)?, "step.surf.uk")?, parse_f64_list(wf.get(3)?, "step.surf.vk")?);
                (expand_knots(&um, &uk)?, expand_knots(&vm, &vk)?)
            } else if extract_sub_entity(args, "BEZIER_SURFACE").is_some() {
                (make_bezier_knots(nu, deg_u)?, make_bezier_knots(nv, deg_v)?)
            } else if extract_sub_entity(args, "QUASI_UNIFORM_SURFACE").is_some() {
                (make_clamped_uniform_knots(nu, deg_u)?, make_clamped_uniform_knots(nv, deg_v)?)
            } else if extract_sub_entity(args, "UNIFORM_SURFACE").is_some() {
                (make_uniform_knots(nu, deg_u)?, make_uniform_knots(nv, deg_v)?)
            } else {
                return None;
            };
            let weights = extract_sub_entity(args, "RATIONAL_B_SPLINE_SURFACE").and_then(|rs| parse_f64_grid(rs.trim(), "step.surf.w"));
            Some(ParsedBsplineSurface { deg_u, deg_v, cp_rows, weights, knots_u, knots_v, u_closed, v_closed })
        }
        _ => None,
    }
}

#[derive(Clone)]
pub(crate) struct BsplineSurface {
    deg_u: usize,
    deg_v: usize,
    cps: Vec<Vec<V3>>,
    weights: Option<Vec<Vec<f64>>>,
    knots_u: Vec<f64>,
    knots_v: Vec<f64>,
    u_min: f64,
    u_max: f64,
    v_min: f64,
    v_max: f64,
    u_closed: bool,
    v_closed: bool,
    grid: Vec<(f64, f64, V3)>,
    bbox_diag: f64,
}

impl BsplineSurface {
    pub(crate) fn from_parsed(p: ParsedBsplineSurface, cps: Vec<Vec<V3>>) -> Option<Self> {
        let nu = cps.len();
        let nv = cps.first()?.len();
        if nu < p.deg_u + 1 || nv < p.deg_v + 1 { return None; }
        if p.knots_u.len() != nu + p.deg_u + 1 || p.knots_v.len() != nv + p.deg_v + 1 { return None; }
        if cps.iter().any(|r| r.len() != nv) { return None; }
        let (u_min, u_max) = (p.knots_u.get(p.deg_u).copied()?, p.knots_u.get(nu).copied()?);
        let (v_min, v_max) = (p.knots_v.get(p.deg_v).copied()?, p.knots_v.get(nv).copied()?);
        if u_max - u_min <= 1e-12 || v_max - v_min <= 1e-12 { return None; }
        let mut s = Self {
            deg_u: p.deg_u, deg_v: p.deg_v, cps, weights: p.weights,
            knots_u: p.knots_u, knots_v: p.knots_v,
            u_min, u_max, v_min, v_max, u_closed: p.u_closed, v_closed: p.v_closed,
            grid: Vec::new(), bbox_diag: 1.0,
        };
        let (gu, gv) = ((nu * 2).clamp(8, 20), (nv * 2).clamp(8, 20));
        let mut grid = Vec::with_capacity((gu + 1) * (gv + 1));
        let mut bmin = V3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
        let mut bmax = V3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
        let mut bu_buf = [0.0_f64; 17];
        let mut bv_buf = [0.0_f64; 17];
        let mut l_buf = [0.0_f64; 17];
        let mut r_buf = [0.0_f64; 17];
        let mut bu_vec = vec![0.0_f64; s.deg_u + 1];
        let mut bv_vec = vec![0.0_f64; s.deg_v + 1];
        let mut lu_vec = vec![0.0_f64; s.deg_u + 1];
        let mut ru_vec = vec![0.0_f64; s.deg_u + 1];
        let mut lv_vec = vec![0.0_f64; s.deg_v + 1];
        let mut rv_vec = vec![0.0_f64; s.deg_v + 1];
        let mut v_spans = Vec::with_capacity(gv + 1);
        let mut v_vals = Vec::with_capacity(gv + 1);
        let mut v_bases = Vec::with_capacity(gv + 1);
        let gvf = f64::from(u32::try_from(gv).unwrap_or(1));
        for iv in 0..=gv {
            let v = v_min + (v_max - v_min) * (f64::from(u32::try_from(iv).unwrap_or(0)) / gvf);
            let vc = s.clamp_or_wrap_v(v);
            let sv = find_span(nv, s.deg_v, vc, &s.knots_v);
            let bv = if s.deg_v <= 16 {
                let len = s.deg_v + 1;
                if let (Some(nb), Some(lb), Some(rb)) = (bv_buf.get_mut(..len), l_buf.get_mut(..len), r_buf.get_mut(..len)) {
                    lb.fill(0.0);
                    rb.fill(0.0);
                    basis_funs_into(sv, vc, s.deg_v, &s.knots_v, nb, lb, rb);
                    nb.to_vec()
                } else {
                    Vec::new()
                }
            } else {
                lv_vec.fill(0.0);
                rv_vec.fill(0.0);
                basis_funs_into(sv, vc, s.deg_v, &s.knots_v, &mut bv_vec, &mut lv_vec, &mut rv_vec);
                bv_vec.clone()
            };
            v_spans.push(sv);
            v_vals.push(v);
            v_bases.push(bv);
        }
        let guf = f64::from(u32::try_from(gu).unwrap_or(1));
        for iu in 0..=gu {
            let u = u_min + (u_max - u_min) * (f64::from(u32::try_from(iu).unwrap_or(0)) / guf);
            let uc = s.clamp_or_wrap_u(u);
            let su = find_span(nu, s.deg_u, uc, &s.knots_u);
            let bu: &[f64] = if s.deg_u <= 16 {
                let len = s.deg_u + 1;
                if let (Some(nb), Some(lb), Some(rb)) = (bu_buf.get_mut(..len), l_buf.get_mut(..len), r_buf.get_mut(..len)) {
                    lb.fill(0.0);
                    rb.fill(0.0);
                    basis_funs_into(su, uc, s.deg_u, &s.knots_u, nb, lb, rb);
                }
                bu_buf.get(..len)?
            } else {
                lu_vec.fill(0.0);
                ru_vec.fill(0.0);
                basis_funs_into(su, uc, s.deg_u, &s.knots_u, &mut bu_vec, &mut lu_vec, &mut ru_vec);
                &bu_vec
            };
            for iv in 0..=gv {
                let (Some(&sv), Some(&v), Some(bv)) = (v_spans.get(iv), v_vals.get(iv), v_bases.get(iv)) else {
                    continue;
                };
                let mut acc = V3::default();
                let mut wsum = 0.0_f64;
                for (i, &ni) in bu.iter().enumerate() {
                    let ri = su.saturating_sub(s.deg_u).saturating_add(i);
                    let Some(row) = s.cps.get(ri) else { continue };
                    let wrow = s.weights.as_ref().and_then(|wr| wr.get(ri));
                    for (j, &nj) in bv.iter().enumerate() {
                        let cj = sv.saturating_sub(s.deg_v).saturating_add(j);
                        let Some(&cp) = row.get(cj) else { continue };
                        let w = wrow.and_then(|wr| wr.get(cj).copied()).unwrap_or(1.0);
                        let coeff = ni * nj * w;
                        acc = acc + cp * coeff;
                        wsum += coeff;
                    }
                }
                if wsum.abs() > 1e-18 && wsum.is_finite() {
                    let pt = acc * (1.0 / wsum);
                    if pt.x.is_finite() && pt.y.is_finite() && pt.z.is_finite() {
                        bmin = V3::new(bmin.x.min(pt.x), bmin.y.min(pt.y), bmin.z.min(pt.z));
                        bmax = V3::new(bmax.x.max(pt.x), bmax.y.max(pt.y), bmax.z.max(pt.z));
                        grid.push((u, v, pt));
                    }
                }
            }
        }
        s.grid = grid;
        let d = (bmax - bmin).size();
        s.bbox_diag = if d.is_finite() && d > 1e-9 { d } else { 1.0 };
        Some(s)
    }

    pub(crate) fn bbox_diag(&self) -> f64 {
        self.bbox_diag
    }

    pub(crate) fn uv_bounds(&self) -> (f64, f64, f64, f64) {
        (self.u_min, self.u_max, self.v_min, self.v_max)
    }

    fn clamp_or_wrap_u(&self, u: f64) -> f64 {
        if self.u_closed {
            self.u_min + (u - self.u_min).rem_euclid(self.u_max - self.u_min)
        } else {
            u.clamp(self.u_min, self.u_max)
        }
    }

    fn clamp_or_wrap_v(&self, v: f64) -> f64 {
        if self.v_closed {
            self.v_min + (v - self.v_min).rem_euclid(self.v_max - self.v_min)
        } else {
            v.clamp(self.v_min, self.v_max)
        }
    }

    pub(crate) fn eval(&self, u: f64, v: f64) -> Option<V3> {
        let u = self.clamp_or_wrap_u(u);
        let v = self.clamp_or_wrap_v(v);
        let nu = self.cps.len();
        let nv = self.cps.first()?.len();
        let su = find_span(nu, self.deg_u, u, &self.knots_u);
        let sv = find_span(nv, self.deg_v, v, &self.knots_v);
        let mut bu_buf = [0.0_f64; 17];
        let mut bv_buf = [0.0_f64; 17];
        let mut l_buf = [0.0_f64; 17];
        let mut r_buf = [0.0_f64; 17];
        let mut bu_vec;
        let mut bv_vec;
        let bu: &[f64] = if self.deg_u <= 16 {
            let len = self.deg_u + 1;
            if let (Some(nb), Some(lb), Some(rb)) = (bu_buf.get_mut(..len), l_buf.get_mut(..len), r_buf.get_mut(..len)) {
                basis_funs_into(su, u, self.deg_u, &self.knots_u, nb, lb, rb);
            }
            bu_buf.get(..len)?
        } else {
            bu_vec = vec![0.0_f64; self.deg_u + 1];
            let mut lv = vec![0.0_f64; self.deg_u + 1];
            let mut rv = vec![0.0_f64; self.deg_u + 1];
            basis_funs_into(su, u, self.deg_u, &self.knots_u, &mut bu_vec, &mut lv, &mut rv);
            &bu_vec
        };
        let bv: &[f64] = if self.deg_v <= 16 {
            let len = self.deg_v + 1;
            if let (Some(nb), Some(lb), Some(rb)) = (bv_buf.get_mut(..len), l_buf.get_mut(..len), r_buf.get_mut(..len)) {
                lb.fill(0.0);
                rb.fill(0.0);
                basis_funs_into(sv, v, self.deg_v, &self.knots_v, nb, lb, rb);
            }
            bv_buf.get(..len)?
        } else {
            bv_vec = vec![0.0_f64; self.deg_v + 1];
            let mut lv = vec![0.0_f64; self.deg_v + 1];
            let mut rv = vec![0.0_f64; self.deg_v + 1];
            basis_funs_into(sv, v, self.deg_v, &self.knots_v, &mut bv_vec, &mut lv, &mut rv);
            &bv_vec
        };
        let mut acc = V3::default();
        let mut wsum = 0.0_f64;
        for (i, &ni) in bu.iter().enumerate() {
            let ri = su.saturating_sub(self.deg_u).saturating_add(i);
            let row = self.cps.get(ri)?;
            let wrow = self.weights.as_ref().and_then(|wr| wr.get(ri));
            for (j, &nj) in bv.iter().enumerate() {
                let cj = sv.saturating_sub(self.deg_v).saturating_add(j);
                let cp = row.get(cj).copied()?;
                let w = wrow.and_then(|wr| wr.get(cj).copied()).unwrap_or(1.0);
                let coeff = ni * nj * w;
                acc = acc + cp * coeff;
                wsum += coeff;
            }
        }
        if wsum.abs() <= 1e-18 || !wsum.is_finite() {
            return None;
        }
        let p = acc * (1.0 / wsum);
        (p.x.is_finite() && p.y.is_finite() && p.z.is_finite()).then_some(p)
    }

    fn du_dv(&self, u: f64, v: f64) -> (V3, V3) {
        let hu = ((self.u_max - self.u_min) * 1e-4).max(1e-7);
        let hv = ((self.v_max - self.v_min) * 1e-4).max(1e-7);
        let (u0, u1, du_len) = if self.u_closed {
            (u - hu, u + hu, 2.0 * hu)
        } else {
            let a = (u - hu).max(self.u_min);
            let b = (u + hu).min(self.u_max);
            (a, b, b - a)
        };
        let (v0, v1, dv_len) = if self.v_closed {
            (v - hv, v + hv, 2.0 * hv)
        } else {
            let a = (v - hv).max(self.v_min);
            let b = (v + hv).min(self.v_max);
            (a, b, b - a)
        };
        let pu = match (self.eval(u1, v), self.eval(u0, v)) {
            (Some(a), Some(b)) if du_len > 1e-12 => (a - b) * (1.0 / du_len),
            _ => V3::X,
        };
        let pv = match (self.eval(u, v1), self.eval(u, v0)) {
            (Some(a), Some(b)) if dv_len > 1e-12 => (a - b) * (1.0 / dv_len),
            _ => V3::Y,
        };
        (pu, pv)
    }

    fn normal(&self, u: f64, v: f64) -> V3 {
        let (du, dv) = self.du_dv(u, v);
        let c = du.cross(dv);
        if c.size() > 1e-12 { c.unit() } else { V3::Z }
    }

    fn project_uv(&self, p: V3) -> (f64, f64) {
        let mut best = (0.5 * (self.u_min + self.u_max), 0.5 * (self.v_min + self.v_max));
        let mut best_d2 = f64::INFINITY;
        for &(gu, gv, gp) in &self.grid {
            let d = gp - p;
            let d2 = d.dot(d);
            if d2 < best_d2 {
                best_d2 = d2;
                best = (gu, gv);
            }
        }
        let (mut u, mut v) = best;
        for _ in 0..8 {
            let Some(q) = self.eval(u, v) else { break };
            let r = q - p;
            let cur_d2 = r.dot(r);
            if cur_d2 <= 1e-18 {
                break;
            }
            let (du, dv) = self.du_dv(u, v);
            let a = du.dot(du);
            let b = du.dot(dv);
            let c = dv.dot(dv);
            let det = a * c - b * b;
            if det.abs() <= 1e-18 {
                break;
            }
            let rhs0 = du.dot(r);
            let rhs1 = dv.dot(r);
            let step_u = (c * rhs0 - b * rhs1) / det;
            let step_v = (a * rhs1 - b * rhs0) / det;
            let mut accepted = false;
            let mut alpha = 1.0_f64;
            for _ in 0..4 {
                let nu = self.clamp_or_wrap_u(u - step_u * alpha);
                let nv = self.clamp_or_wrap_v(v - step_v * alpha);
                if let Some(nq) = self.eval(nu, nv) {
                    let nr = nq - p;
                    if nr.dot(nr) <= cur_d2 {
                        let moved = (nu - u).abs() + (nv - v).abs();
                        u = nu;
                        v = nv;
                        accepted = true;
                        if moved < 1e-9 {
                            return (u, v);
                        }
                        break;
                    }
                }
                alpha *= 0.5;
            }
            if !accepted {
                break;
            }
        }
        (u, v)
    }
}

#[derive(Clone)]
pub(crate) enum FreeformSurface {
    Bspline(BsplineSurface),
    Revolution {
        profile: Vec<V3>,
        origin: V3,
        axis: V3,
    },
    Extrusion {
        profile: Vec<V3>,
        dir: V3,
    },
    Offset {
        base: Box<FreeformSurface>,
        distance: f64,
    },
}

fn eval_polyline(pts: &[V3], t: f64) -> V3 {
    if pts.is_empty() {
        return V3::default();
    }
    let last = pts.len() - 1;
    if last == 0 {
        return pts.first().copied().unwrap_or_default();
    }
    let scaled = t.clamp(0.0, 1.0) * f64::from(u32::try_from(last).unwrap_or(1));
    let mut idx = 0_usize;
    while idx + 1 < last && f64::from(u32::try_from(idx + 1).unwrap_or(1)) <= scaled {
        idx += 1;
    }
    let frac = (scaled - f64::from(u32::try_from(idx).unwrap_or(0))).clamp(0.0, 1.0);
    let a = pts.get(idx).copied().unwrap_or_default();
    let b = pts.get(idx + 1).copied().unwrap_or(a);
    a + (b - a) * frac
}

fn project_polyline(pts: &[V3], p: V3) -> f64 {
    if pts.len() < 2 {
        return 0.0;
    }
    let n = pts.len() - 1;
    let mut best_t = 0.0;
    let mut best_d2 = f64::INFINITY;
    for i in 0..n {
        let (Some(&a), Some(&b)) = (pts.get(i), pts.get(i + 1)) else {
            continue;
        };
        let ab = b - a;
        let len2 = ab.dot(ab);
        let s = if len2 > 1e-18 {
            ((p - a).dot(ab) / len2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let d = (a + ab * s) - p;
        let d2 = d.dot(d);
        if d2 < best_d2 {
            best_d2 = d2;
            best_t = (f64::from(u32::try_from(i).unwrap_or(0)) + s)
                / f64::from(u32::try_from(n).unwrap_or(1));
        }
    }
    best_t
}

fn rotate_around(p: V3, origin: V3, axis: V3, angle: f64) -> V3 {
    let v = p - origin;
    let (sa, ca) = angle.sin_cos();
    origin + v * ca + axis.cross(v) * sa + axis * (axis.dot(v) * (1.0 - ca))
}

impl FreeformSurface {
    pub(crate) fn bbox_diag(&self) -> f64 {
        match self {
            Self::Bspline(b) => b.bbox_diag(),
            Self::Offset { base, .. } => base.bbox_diag(),
            _ => 1.0,
        }
    }

    pub(crate) fn uv_bounds(&self) -> Option<(f64, f64, f64, f64)> {
        match self {
            Self::Bspline(b) => Some(b.uv_bounds()),
            Self::Offset { base, .. } => base.uv_bounds(),
            _ => None,
        }
    }

    pub(crate) fn eval(&self, u: f64, v: f64) -> Option<V3> {
        match self {
            Self::Bspline(b) => b.eval(u, v),
            Self::Revolution { profile, origin, axis } => {
                let p = eval_polyline(profile, v);
                Some(rotate_around(p, *origin, *axis, u))
            }
            Self::Extrusion { profile, dir } => Some(eval_polyline(profile, u) + *dir * v),
            Self::Offset { base, distance } => {
                let p = base.eval(u, v)?;
                Some(p + base.normal(u, v) * *distance)
            }
        }
    }

    pub(crate) fn normal(&self, u: f64, v: f64) -> V3 {
        match self {
            Self::Bspline(b) => b.normal(u, v),
            Self::Revolution { profile, origin, axis } => {
                let du = 1e-3;
                let dv = 1e-3;
                let p0 = rotate_around(eval_polyline(profile, v), *origin, *axis, u);
                let pu = rotate_around(eval_polyline(profile, v), *origin, *axis, u + du) - p0;
                let pv = rotate_around(eval_polyline(profile, (v + dv).min(1.0)), *origin, *axis, u)
                    - rotate_around(eval_polyline(profile, (v - dv).max(0.0)), *origin, *axis, u);
                let c = pu.cross(pv);
                if c.size() > 1e-12 { c.unit() } else { V3::Z }
            }
            Self::Extrusion { profile, dir } => {
                let dv = 1e-3;
                let pu = eval_polyline(profile, (u + dv).min(1.0))
                    - eval_polyline(profile, (u - dv).max(0.0));
                let c = pu.cross(*dir);
                if c.size() > 1e-12 { c.unit() } else { V3::Z }
            }
            Self::Offset { base, .. } => base.normal(u, v),
        }
    }

    pub(crate) fn u_period(&self) -> Option<f64> {
        match self {
            Self::Bspline(b) if b.u_closed => Some(b.u_max - b.u_min),
            Self::Revolution { .. } => Some(TAU),
            Self::Offset { base, .. } => base.u_period(),
            _ => None,
        }
    }

    pub(crate) fn v_period(&self) -> Option<f64> {
        match self {
            Self::Bspline(b) if b.v_closed => Some(b.v_max - b.v_min),
            Self::Offset { base, .. } => base.v_period(),
            _ => None,
        }
    }

    pub(crate) fn project_uv(&self, p: V3) -> (f64, f64) {
        match self {
            Self::Bspline(b) => b.project_uv(p),
            Self::Revolution { profile, origin, axis } => {
                let ex = axis.normal();
                let ey = axis.cross(ex).unit();
                let d = p - *origin;
                let z = d.dot(*axis);
                let r = d.dot(ex).hypot(d.dot(ey));
                let theta = d.dot(ey).atan2(d.dot(ex));
                let mut best_v = 0.0;
                let mut best_d2 = f64::INFINITY;
                let mut best_ang_ref = 0.0;
                let n = profile.len().saturating_sub(1).max(1);
                for i in 0..n {
                    let (Some(&a), Some(&b)) = (profile.get(i), profile.get(i + 1)) else {
                        continue;
                    };
                    let da = a - *origin;
                    let db = b - *origin;
                    let (ra, za) = (da.dot(ex).hypot(da.dot(ey)), da.dot(*axis));
                    let (rb, zb) = (db.dot(ex).hypot(db.dot(ey)), db.dot(*axis));
                    let (dr, dz) = (rb - ra, zb - za);
                    let l2 = dr * dr + dz * dz;
                    let s = if l2 > 1e-18 {
                        (((r - ra) * dr + (z - za) * dz) / l2).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let (rr, zz) = (ra + dr * s, za + dz * s);
                    let d2 = (rr - r) * (rr - r) + (zz - z) * (zz - z);
                    if d2 + 1e-12 < best_d2 {
                        best_d2 = d2;
                        best_v = (f64::from(u32::try_from(i).unwrap_or(0)) + s)
                            / f64::from(u32::try_from(n).unwrap_or(1));
                        let pm = a + (b - a) * s - *origin;
                        best_ang_ref = pm.dot(ey).atan2(pm.dot(ex));
                    }
                }
                (theta - best_ang_ref, best_v)
            }
            Self::Extrusion { profile, dir } => {
                let p0 = profile.first().copied().unwrap_or_default();
                let v = (p - p0).dot(*dir);
                let proj = p - *dir * v;
                let u = project_polyline(profile, proj);
                (u, v)
            }
            Self::Offset { base, .. } => base.project_uv(p),
        }
    }
}
