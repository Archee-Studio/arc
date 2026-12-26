#![forbid(unsafe_code)]

use crate::vector::V3;
use serde::{Deserialize, Serialize};
use std::f64::consts::{FRAC_PI_2, PI, TAU};
use thiserror::Error;

pub const MAX_NURBS_DEGREE: usize = 15;
const NM: usize = 16;
const KE: f64 = 1e-12;
const DE: f64 = 1e-15;
type B = [f64; NM];
pub type Domain2 = ([f64; 2], [f64; 2]);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum NurbsError {
    #[error("deg>15")]
    DegreeTooHigh,
    #[error("knots")]
    InvalidKnots,
    #[error("ctrl")]
    InvalidControl,
    #[error("range")]
    ParameterOutOfRange,
    #[error("geom")]
    InvalidGeometry,
    #[error("compat")]
    IncompatibleCurves,
    #[error("op")]
    InvalidOp,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
struct P(f64, f64, f64, f64);

impl P {
    fn new(v: V3, w: f64) -> Self {
        Self(v.x * w, v.y * w, v.z * w, w)
    }
    fn sc(self, s: f64) -> Self {
        Self(self.0 * s, self.1 * s, self.2 * s, self.3 * s)
    }
    fn ma(self, o: Self, s: f64) -> Self {
        Self(
            o.0.mul_add(s, self.0),
            o.1.mul_add(s, self.1),
            o.2.mul_add(s, self.2),
            o.3.mul_add(s, self.3),
        )
    }
    fn xyz(self) -> V3 {
        V3::new(self.0, self.1, self.2)
    }
    fn pr(self) -> V3 {
        if self.3.abs() <= DE {
            V3::default()
        } else {
            self.xyz() * (1.0 / self.3)
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Continuity {
    Discontinuous,
    G0,
    G1,
    G2,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SurfaceJet {
    pub point: V3,
    pub du: V3,
    pub dv: V3,
    pub duu: V3,
    pub duv: V3,
    pub dvv: V3,
    pub normal: V3,
    pub gaussian_k: f64,
    pub mean_h: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TriMesh {
    pub positions: Vec<V3>,
    pub normals: Vec<V3>,
    pub uvs: Vec<[f64; 2]>,
    pub indices: Vec<[u32; 3]>,
}

fn g(s: &[f64], i: usize) -> f64 {
    s.get(i).copied().unwrap_or(0.0)
}
fn st(s: &mut [f64], i: usize, v: f64) {
    if let Some(x) = s.get_mut(i) {
        *x = v;
    }
}
fn fu(n: usize) -> f64 {
    f64::from(u32::try_from(n).unwrap_or(0))
}
fn sd(a: f64, b: f64) -> f64 {
    if b.abs() <= DE { 0.0 } else { a / b }
}
fn hs<'a>(c: impl Iterator<Item = &'a P>, w: &[f64], n: usize) -> P {
    c.zip(w)
        .take(n)
        .fold(P::default(), |a, (p, &b)| a.ma(*p, b))
}

fn chk_k(d: usize, n: usize, k: &[f64]) -> Result<(), NurbsError> {
    if d > MAX_NURBS_DEGREE {
        return Err(NurbsError::DegreeTooHigh);
    }
    if n < d + 1 || k.len() != n + d + 1 || g(k, n) <= g(k, d) + KE {
        return Err(NurbsError::InvalidKnots);
    }
    let mut pr = f64::NEG_INFINITY;
    for &v in k {
        if !v.is_finite() || v + KE < pr {
            return Err(NurbsError::InvalidKnots);
        }
        pr = v;
    }
    Ok(())
}

fn to_p(pts: &[(V3, f64)]) -> Result<Vec<P>, NurbsError> {
    pts.iter()
        .map(|&(p, w)| {
            if p.x.is_finite() && p.y.is_finite() && p.z.is_finite() && w.is_finite() && w > 0.0 {
                Ok(P::new(p, w))
            } else {
                Err(NurbsError::InvalidControl)
            }
        })
        .collect()
}

fn span(n: usize, d: usize, u: f64, k: &[f64]) -> Result<usize, NurbsError> {
    let (u0, u1) = (g(k, d), g(k, n));
    if !u.is_finite() || u < u0 - KE || u > u1 + KE {
        return Err(NurbsError::ParameterOutOfRange);
    }
    let uc = u.clamp(u0, u1);
    if uc >= u1 - KE {
        return Ok(n - 1);
    }
    let (mut lo, mut hi, mut mid) = (d, n, (d + n) / 2);
    loop {
        if uc < g(k, mid) {
            hi = mid;
        } else if uc >= g(k, mid + 1) {
            lo = mid;
        } else {
            return Ok(mid);
        }
        let nx = (lo + hi) / 2;
        if nx == mid {
            return Ok(mid);
        }
        mid = nx;
    }
}

fn basis(sp: usize, u: f64, d: usize, k: &[f64]) -> B {
    let (mut n, mut l, mut r) = ([0.0; NM], [0.0; NM], [0.0; NM]);
    st(&mut n, 0, 1.0);
    for j in 1..=d {
        st(&mut l, j, u - g(k, sp + 1 - j));
        st(&mut r, j, g(k, sp + j) - u);
        let mut s = 0.0;
        for q in 0..j {
            let (rq, lj) = (g(&r, q + 1), g(&l, j - q));
            let t = sd(g(&n, q), rq + lj);
            st(&mut n, q, rq.mul_add(t, s));
            s = lj * t;
        }
        st(&mut n, j, s);
    }
    n
}

fn d_step(prev: &B, sp: usize, p: usize, k: &[f64]) -> B {
    let mut out = [0.0; NM];
    let pf = fu(p);
    for r in 0..=p {
        let a = if r > 0 {
            sd(g(prev, r - 1), g(k, sp + r) - g(k, sp + r - p))
        } else {
            0.0
        };
        let b = if r < p {
            sd(g(prev, r), g(k, sp + r + 1) - g(k, sp + r + 1 - p))
        } else {
            0.0
        };
        st(&mut out, r, pf * (a - b));
    }
    out
}

fn basis_d2(sp: usize, u: f64, d: usize, k: &[f64]) -> [B; 3] {
    if d == 0 {
        return [basis(sp, u, 0, k), [0.0; NM], [0.0; NM]];
    }
    let n_m1 = basis(sp, u, d - 1, k);
    let d1 = d_step(&n_m1, sp, d, k);
    let d2 = if d >= 2 {
        d_step(&d_step(&basis(sp, u, d - 2, k), sp, d - 1, k), sp, d, k)
    } else {
        [0.0; NM]
    };
    [basis(sp, u, d, k), d1, d2]
}

fn arc_k(sw: f64) -> (usize, f64, f64, Vec<f64>) {
    let a = sw.abs();
    let n = if a <= FRAC_PI_2 + KE {
        1
    } else if a <= PI + KE {
        2
    } else if a <= 3.0 * FRAC_PI_2 + KE {
        3
    } else {
        4
    };
    let dt = sw / fu(n);
    let mut k = vec![0.0, 0.0, 0.0];
    for i in 1..n {
        let v = fu(i) / fu(n);
        k.extend([v, v]);
    }
    k.extend([1.0, 1.0, 1.0]);
    (n, dt, (dt * 0.5).cos(), k)
}

fn boehm(d: usize, k: &[f64], c: &[P], u: f64, t: usize) -> Result<(Vec<f64>, Vec<P>), NurbsError> {
    if t == 0 {
        return Ok((k.to_vec(), c.to_vec()));
    }
    let (n, sp) = (c.len(), span(c.len(), d, u, k)?);
    let (mut m, mut ix) = (0_usize, sp);
    while (g(k, ix) - u).abs() <= KE {
        m += 1;
        if ix == 0 {
            break;
        }
        ix -= 1;
    }
    if m + t > d + 1 {
        return Err(NurbsError::InvalidOp);
    }
    let mut nk = Vec::with_capacity(k.len() + t);
    nk.extend(k.iter().take(sp + 1).copied());
    nk.extend(std::iter::repeat_n(u, t));
    nk.extend(k.iter().skip(sp + 1).copied());
    let (mut nc, kp, mut rw) = (
        vec![P::default(); n + t],
        sp.saturating_sub(d),
        [P::default(); NM],
    );
    nc.iter_mut().take(kp + 1).zip(c).for_each(|(a, b)| *a = *b);
    nc.iter_mut()
        .skip(sp - m + t)
        .zip(c.iter().skip(sp - m))
        .for_each(|(a, b)| *a = *b);
    rw.iter_mut()
        .take(d - m + 1)
        .zip(c.iter().skip(kp))
        .for_each(|(a, b)| *a = *b);
    for step in 1..=t {
        let (l, cnt) = (sp - d + step, d.saturating_sub(step + m));
        for i in 0..=cnt {
            let al = sd(u - g(k, l + i), g(k, i + sp + 1) - g(k, l + i));
            let (p0, p1) = (
                rw.get(i).copied().unwrap_or_default(),
                rw.get(i + 1).copied().unwrap_or_default(),
            );
            if let Some(s) = rw.get_mut(i) {
                *s = p0.sc(1.0 - al).ma(p1, al);
            }
        }
        if let (Some(a), Some(b)) = (nc.get_mut(l), rw.first()) {
            *a = *b;
        }
        if let (Some(a), Some(b)) = (nc.get_mut(sp + t - step - m), rw.get(cnt)) {
            *a = *b;
        }
    }
    nc.iter_mut()
        .take(sp - m)
        .skip(sp - d + t + 1)
        .zip(rw.iter().skip(1))
        .for_each(|(a, b)| *a = *b);
    Ok((nk, nc))
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NurbsCurve {
    degree: usize,
    knots: Vec<f64>,
    ctrl: Vec<P>,
}

impl NurbsCurve {
    pub fn new(degree: usize, knots: Vec<f64>, pts: &[(V3, f64)]) -> Result<Self, NurbsError> {
        chk_k(degree, pts.len(), &knots)?;
        Ok(Self {
            degree,
            knots,
            ctrl: to_p(pts)?,
        })
    }
    pub fn line(a: V3, b: V3) -> Result<Self, NurbsError> {
        Self::new(1, vec![0.0, 0.0, 1.0, 1.0], &[(a, 1.0), (b, 1.0)])
    }

    pub fn circular_arc(
        c: V3,
        xa: V3,
        ya: V3,
        r: f64,
        s0: f64,
        sw: f64,
    ) -> Result<Self, NurbsError> {
        if !r.is_finite()
            || r <= DE
            || !s0.is_finite()
            || !sw.is_finite()
            || sw.abs() <= KE
            || sw.abs() > TAU + KE
        {
            return Err(NurbsError::InvalidGeometry);
        }
        let ux = xa.unit();
        let uy = (ya - ux * ya.dot(ux)).unit();
        let ((na, dt, wm, knots), sg) = (arc_k(sw), if sw >= 0.0 { 1.0 } else { -1.0 });
        let (mut p0, mut t0) = (
            c + (ux * s0.cos() + uy * s0.sin()) * r,
            (uy * s0.cos() - ux * s0.sin()) * sg,
        );
        let (mut ctrl, mut ang) = (vec![P::new(p0, 1.0)], s0);
        for _ in 0..na {
            ang += dt;
            let (si, co) = ang.sin_cos();
            let (p2, t2) = (c + (ux * co + uy * si) * r, (uy * co - ux * si) * sg);
            let (rh, d) = (p2 - p0, t0.dot(t2));
            let al = sd(rh.dot(t0) - rh.dot(t2) * d, d.mul_add(-d, 1.0));
            ctrl.extend([P::new(p0 + t0 * al, wm), P::new(p2, 1.0)]);
            p0 = p2;
            t0 = t2;
        }
        Ok(Self {
            degree: 2,
            knots,
            ctrl,
        })
    }

    #[must_use]
    pub fn degree(&self) -> usize {
        self.degree
    }
    #[must_use]
    pub fn knots(&self) -> &[f64] {
        &self.knots
    }
    #[must_use]
    pub fn control_points(&self) -> Vec<(V3, f64)> {
        self.ctrl.iter().map(|h| (h.pr(), h.3)).collect()
    }
    pub fn domain(&self) -> Result<(f64, f64), NurbsError> {
        Ok((g(&self.knots, self.degree), g(&self.knots, self.ctrl.len())))
    }
    fn h_eval(&self, sp: usize, w: &B) -> P {
        hs(self.ctrl.iter().skip(sp - self.degree), w, self.degree + 1)
    }

    pub fn eval(&self, u: f64) -> Result<V3, NurbsError> {
        let sp = span(self.ctrl.len(), self.degree, u, &self.knots)?;
        Ok(self
            .h_eval(sp, &basis(sp, u, self.degree, &self.knots))
            .pr())
    }

    pub fn eval_ders(&self, u: f64) -> Result<[V3; 3], NurbsError> {
        let sp = span(self.ctrl.len(), self.degree, u, &self.knots)?;
        let [d0, d1, d2] = basis_d2(sp, u, self.degree, &self.knots);
        let (h0, h1, h2) = (
            self.h_eval(sp, &d0),
            self.h_eval(sp, &d1),
            self.h_eval(sp, &d2),
        );
        if h0.3.abs() <= DE {
            return Ok([V3::default(); 3]);
        }
        let inv = 1.0 / h0.3;
        let c0 = h0.xyz() * inv;
        let c1 = (h1.xyz() - c0 * h1.3) * inv;
        Ok([c0, c1, (h2.xyz() - c1 * (2.0 * h1.3) - c0 * h2.3) * inv])
    }

    pub fn insert_knot(&self, u: f64, t: usize) -> Result<Self, NurbsError> {
        let (knots, ctrl) = boehm(self.degree, &self.knots, &self.ctrl, u, t)?;
        Ok(Self {
            degree: self.degree,
            knots,
            ctrl,
        })
    }

    pub fn continuity(
        &self,
        nxt: &Self,
        tp: f64,
        tt: f64,
        tk: f64,
    ) -> Result<Continuity, NurbsError> {
        let ([p0, d1a, d2a], [p1, d1b, d2b]) = (
            self.eval_ders(self.domain()?.1)?,
            nxt.eval_ders(nxt.domain()?.0)?,
        );
        if (p0 - p1).size() > tp {
            return Ok(Continuity::Discontinuous);
        }
        let (sa, sb) = (d1a.size(), d1b.size());
        if sa <= DE || sb <= DE {
            return Ok(Continuity::G0);
        }
        let (ta, tb) = (d1a * (1.0 / sa), d1b * (1.0 / sb));
        if ta.dot(tb) < 0.0 || ta.cross(tb).size() > tt {
            return Ok(Continuity::G0);
        }
        let (ka, kb) = (
            (d2a - ta * d2a.dot(ta)) * (1.0 / (sa * sa)),
            (d2b - tb * d2b.dot(tb)) * (1.0 / (sb * sb)),
        );
        Ok(if (ka - kb).size() <= tk {
            Continuity::G2
        } else {
            Continuity::G1
        })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NurbsSurface {
    du: usize,
    dv: usize,
    ku: Vec<f64>,
    kv: Vec<f64>,
    nu: usize,
    nv: usize,
    ctrl: Vec<P>,
}

fn same(a: &NurbsCurve, b: &NurbsCurve) -> bool {
    a.degree == b.degree
        && a.ctrl.len() == b.ctrl.len()
        && a.knots.len() == b.knots.len()
        && a.knots
            .iter()
            .zip(&b.knots)
            .all(|(x, y)| (x - y).abs() <= KE)
}
fn btab(n: usize, d: usize, k: &[f64], ps: &[f64]) -> Result<Vec<(usize, B)>, NurbsError> {
    ps.iter()
        .map(|&t| {
            let s = span(n, d, t, k)?;
            Ok((s - d, basis(s, t, d, k)))
        })
        .collect()
}

impl NurbsSurface {
    pub fn new(
        du: usize,
        dv: usize,
        ku: Vec<f64>,
        kv: Vec<f64>,
        gr: &[Vec<(V3, f64)>],
    ) -> Result<Self, NurbsError> {
        let (nu, nv) = (gr.len(), gr.first().map_or(0, Vec::len));
        if nu == 0 || nv == 0 || gr.iter().any(|r| r.len() != nv) {
            return Err(NurbsError::InvalidControl);
        }
        chk_k(du, nu, &ku)?;
        chk_k(dv, nv, &kv)?;
        let mut ctrl = Vec::with_capacity(nu * nv);
        for r in gr {
            ctrl.extend(to_p(r)?);
        }
        Ok(Self {
            du,
            dv,
            ku,
            kv,
            nu,
            nv,
            ctrl,
        })
    }

    pub fn ruled(c0: &NurbsCurve, c1: &NurbsCurve) -> Result<Self, NurbsError> {
        if !same(c0, c1) {
            return Err(NurbsError::IncompatibleCurves);
        }
        let ctrl = c0
            .ctrl
            .iter()
            .zip(&c1.ctrl)
            .flat_map(|(a, b)| [*a, *b])
            .collect();
        Ok(Self {
            du: c0.degree,
            dv: 1,
            ku: c0.knots.clone(),
            kv: vec![0.0, 0.0, 1.0, 1.0],
            nu: c0.ctrl.len(),
            nv: 2,
            ctrl,
        })
    }

    pub fn lofted(sec: &[NurbsCurve], dv: usize) -> Result<Self, NurbsError> {
        let (f, nv) = (
            sec.first().ok_or(NurbsError::IncompatibleCurves)?,
            sec.len(),
        );
        if dv > MAX_NURBS_DEGREE || nv < dv + 1 || !sec.iter().skip(1).all(|s| same(f, s)) {
            return Err(NurbsError::IncompatibleCurves);
        }
        let (nu, ni) = (f.ctrl.len(), nv - dv - 1);
        let ctrl = (0..nu)
            .flat_map(|i| {
                sec.iter()
                    .map(move |s| s.ctrl.get(i).copied().unwrap_or_default())
            })
            .collect();
        let mut kv = vec![0.0; dv + 1];
        kv.extend((1..=ni).map(|i| fu(i) / fu(ni + 1)));
        kv.extend(std::iter::repeat_n(1.0, dv + 1));
        Ok(Self {
            du: f.degree,
            dv,
            ku: f.knots.clone(),
            kv,
            nu,
            nv,
            ctrl,
        })
    }

    pub fn revolved(prof: &NurbsCurve, orig: V3, ax: V3, sw: f64) -> Result<Self, NurbsError> {
        if ax.size() <= KE || !sw.is_finite() || sw.abs() <= KE || sw.abs() > TAU + KE {
            return Err(NurbsError::InvalidGeometry);
        }
        let (z, (na, _, wm, kv)) = (ax.unit(), arc_k(sw));
        let (nv, mut ctrl) = (
            2 * na + 1,
            Vec::with_capacity(prof.ctrl.len() * (2 * na + 1)),
        );
        for &hp in &prof.ctrl {
            let p = hp.pr();
            let axp = z * (p - orig).dot(z);
            let rad = p - orig - axp;
            let r = rad.size();
            if r <= DE {
                ctrl.extend((0..nv).map(|j| P::new(p, if j % 2 == 1 { hp.3 * wm } else { hp.3 })));
            } else {
                let x = rad * (1.0 / r);
                let arc = NurbsCurve::circular_arc(orig + axp, x, z.cross(x), r, 0.0, sw)?;
                ctrl.extend(arc.ctrl.iter().map(|a| P::new(a.pr(), a.3 * hp.3)));
            }
        }
        Ok(Self {
            du: prof.degree,
            dv: 2,
            ku: prof.knots.clone(),
            kv,
            nu: prof.ctrl.len(),
            nv,
            ctrl,
        })
    }

    pub fn domain(&self) -> Result<Domain2, NurbsError> {
        Ok((
            [g(&self.ku, self.du), g(&self.ku, self.nu)],
            [g(&self.kv, self.dv), g(&self.kv, self.nv)],
        ))
    }
    fn cp(&self, i: usize, j: usize) -> P {
        self.ctrl.get(i * self.nv + j).copied().unwrap_or_default()
    }
    fn tr(&self) -> Self {
        let ctrl = (0..self.nv)
            .flat_map(|j| (0..self.nu).map(move |i| self.cp(i, j)))
            .collect();
        Self {
            du: self.dv,
            dv: self.du,
            ku: self.kv.clone(),
            kv: self.ku.clone(),
            nu: self.nv,
            nv: self.nu,
            ctrl,
        }
    }

    pub fn eval(&self, u: f64, v: f64) -> Result<V3, NurbsError> {
        let (su, sv) = (
            span(self.nu, self.du, u, &self.ku)?,
            span(self.nv, self.dv, v, &self.kv)?,
        );
        let (nu, nv) = (
            basis(su, u, self.du, &self.ku),
            basis(sv, v, self.dv, &self.kv),
        );
        let (bu, bv, mut ac) = (su - self.du, sv - self.dv, P::default());
        for i in 0..=self.du {
            ac = ac.ma(
                hs(
                    self.ctrl.iter().skip((bu + i) * self.nv + bv),
                    &nv,
                    self.dv + 1,
                ),
                g(&nu, i),
            );
        }
        Ok(ac.pr())
    }

    pub fn eval_jet(&self, u: f64, v: f64) -> Result<SurfaceJet, NurbsError> {
        let (su, sv) = (
            span(self.nu, self.du, u, &self.ku)?,
            span(self.nv, self.dv, v, &self.kv)?,
        );
        let (dbu, dbv) = (
            basis_d2(su, u, self.du, &self.ku),
            basis_d2(sv, v, self.dv, &self.kv),
        );
        let (bu, bv, mut sk) = (su - self.du, sv - self.dv, [[P::default(); 3]; 3]);
        for (dr, br) in sk.iter_mut().zip(&dbu) {
            for j in 0..=self.dv {
                let mut col = P::default();
                for i in 0..=self.du {
                    col = col.ma(self.cp(bu + i, bv + j), g(br, i));
                }
                for (ds, dvr) in dr.iter_mut().zip(&dbv) {
                    *ds = ds.ma(col, g(dvr, j));
                }
            }
        }
        let [[h00, h01, h02], [h10, h11, _], [h20, _, _]] = sk;
        let inv = sd(1.0, h00.3);
        let point = h00.xyz() * inv;
        let (du, dv) = (
            (h10.xyz() - point * h10.3) * inv,
            (h01.xyz() - point * h01.3) * inv,
        );
        let (duu, dvv) = (
            (h20.xyz() - du * (2.0 * h10.3) - point * h20.3) * inv,
            (h02.xyz() - dv * (2.0 * h01.3) - point * h02.3) * inv,
        );
        let duv = (h11.xyz() - dv * h10.3 - du * h01.3 - point * h11.3) * inv;
        let rn = du.cross(dv);
        let normal = if rn.size() > DE {
            rn * (1.0 / rn.size())
        } else {
            V3::Z
        };
        let (e1, f1, g1, l2, m2, n2) = (
            du.dot(du),
            du.dot(dv),
            dv.dot(dv),
            duu.dot(normal),
            duv.dot(normal),
            dvv.dot(normal),
        );
        let den = e1.mul_add(g1, -(f1 * f1));
        let (gaussian_k, mean_h) = if den.abs() > DE {
            (
                l2.mul_add(n2, -(m2 * m2)) / den,
                e1.mul_add(n2, (-2.0 * f1).mul_add(m2, g1 * l2)) / (2.0 * den),
            )
        } else {
            (0.0, 0.0)
        };
        Ok(SurfaceJet {
            point,
            du,
            dv,
            duu,
            duv,
            dvv,
            normal,
            gaussian_k,
            mean_h,
        })
    }

    pub fn eval_grid_params(&self, us: &[f64], vs: &[f64]) -> Result<Vec<V3>, NurbsError> {
        if us.is_empty() || vs.is_empty() {
            return Err(NurbsError::InvalidOp);
        }
        let (ut, vt) = (
            btab(self.nu, self.du, &self.ku, us)?,
            btab(self.nv, self.dv, &self.kv, vs)?,
        );
        let (mut stp, mut out) = (
            vec![P::default(); self.nv],
            Vec::with_capacity(us.len() * vs.len()),
        );
        for &(bu, ref ub) in &ut {
            for (j, sl) in stp.iter_mut().enumerate() {
                let mut col = P::default();
                for i in 0..=self.du {
                    col = col.ma(self.cp(bu + i, j), g(ub, i));
                }
                *sl = col;
            }
            for &(bv, ref vb) in &vt {
                out.push(hs(stp.iter().skip(bv), vb, self.dv + 1).pr());
            }
        }
        Ok(out)
    }

    pub fn eval_grid(&self, nu_s: usize, nv_s: usize) -> Result<Vec<V3>, NurbsError> {
        if nu_s < 2 || nv_s < 2 {
            return Err(NurbsError::InvalidOp);
        }
        let ([u0, u1], [v0, v1]) = self.domain()?;
        self.eval_grid_params(&ls(u0, u1, nu_s), &ls(v0, v1, nv_s))
    }

    pub fn insert_knot_u(&self, u: f64, t: usize) -> Result<Self, NurbsError> {
        Ok(self.tr().insert_knot_v(u, t)?.tr())
    }

    pub fn insert_knot_v(&self, v: f64, t: usize) -> Result<Self, NurbsError> {
        let (mut nk, mut nnv, mut ctrl) = (Vec::new(), 0_usize, Vec::new());
        for r in self.ctrl.chunks_exact(self.nv) {
            let (k, nr) = boehm(self.dv, &self.kv, r, v, t)?;
            nk = k;
            nnv = nr.len();
            ctrl.extend(nr);
        }
        Ok(Self {
            du: self.du,
            dv: self.dv,
            ku: self.ku.clone(),
            kv: nk,
            nu: self.nu,
            nv: nnv,
            ctrl,
        })
    }

    pub fn tessellate_adaptive(&self, tol: f64, max_depth: usize) -> Result<TriMesh, NurbsError> {
        if !tol.is_finite() || tol <= 0.0 {
            return Err(NurbsError::InvalidOp);
        }
        let ([u0, u1], [v0, v1]) = self.domain()?;
        let (mut us, mut vs) = (ls(u0, u1, 5), ls(v0, v1, 5));
        for _ in 0..max_depth {
            let (nu, su) = refine(self, &us, &vs, tol, 0)?;
            let (nv, sv) = refine(self, &vs, &nu, tol, 1)?;
            us = nu;
            vs = nv;
            if su == 0 && sv == 0 {
                break;
            }
        }
        build_mesh(self, &us, &vs)
    }
}

fn refine(
    s: &NurbsSurface,
    pr: &[f64],
    cr: &[f64],
    tol: f64,
    ax: u8,
) -> Result<(Vec<f64>, usize), NurbsError> {
    let (mut out, mut sp) = (Vec::with_capacity(pr.len() * 2), 0_usize);
    for w in pr.windows(2) {
        if let [a, b] = *w {
            out.push(a);
            let m = 0.5 * (a + b);
            let ev = |t: f64, c: f64| if ax == 0 { s.eval(t, c) } else { s.eval(c, t) };
            let mut hit = false;
            for &c in cr {
                if (ev(m, c)? - ev(a, c)?.mix(ev(b, c)?, 0.5)).size() > tol {
                    hit = true;
                    break;
                }
            }
            if hit {
                out.push(m);
                sp += 1;
            }
        }
    }
    if let Some(&l) = pr.last() {
        out.push(l);
    }
    Ok((out, sp))
}

fn build_mesh(s: &NurbsSurface, us: &[f64], vs: &[f64]) -> Result<TriMesh, NurbsError> {
    let (nu, nv) = (us.len(), vs.len());
    let (mut positions, mut normals, mut uvs) = (
        Vec::with_capacity(nu * nv),
        Vec::with_capacity(nu * nv),
        Vec::with_capacity(nu * nv),
    );
    for &u in us {
        for &v in vs {
            let j = s.eval_jet(u, v)?;
            positions.push(j.point);
            normals.push(j.normal);
            uvs.push([u, v]);
        }
    }
    let mut indices = Vec::with_capacity((nu - 1) * (nv - 1) * 2);
    let ix = |x: usize| u32::try_from(x).ok().ok_or(NurbsError::InvalidOp);
    for i in 0..(nu - 1) {
        for j in 0..(nv - 1) {
            let (a, b, c, d) = (
                ix(i * nv + j)?,
                ix((i + 1) * nv + j)?,
                ix((i + 1) * nv + j + 1)?,
                ix(i * nv + j + 1)?,
            );
            indices.extend([[a, b, c], [a, c, d]]);
        }
    }
    Ok(TriMesh {
        positions,
        normals,
        uvs,
        indices,
    })
}

fn ls(a: f64, b: f64, n: usize) -> Vec<f64> {
    let d = fu(n - 1);
    (0..n).map(|i| (b - a).mul_add(fu(i) / d, a)).collect()
}

#[cfg(test)]
#[path = "nurbs.test.rs"]
mod tests;
