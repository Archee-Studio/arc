use std::fmt;

use crate::calculix::cert::RESIDUAL_FLOOR;
use crate::error::SimError;

#[derive(Debug, Clone, PartialEq)]
pub struct Variable {
    pub name: String,
    pub init: f64,
    pub min: f64,
    pub max: f64,
}

impl Variable {
    pub fn new(name: impl Into<String>, init: f64, min: f64, max: f64) -> Self {
        Self { name: name.into(), init, min, max }
    }

    pub fn unbounded(name: impl Into<String>, init: f64) -> Self {
        Self::new(name, init, f64::NEG_INFINITY, f64::INFINITY)
    }
}

pub type ResidualFn = Box<dyn Fn(&[f64]) -> f64>;
pub type GradientFn = Box<dyn Fn(&[f64]) -> Vec<f64>>;

pub struct Constraint {
    pub name: String,
    residual: ResidualFn,
    gradient: Option<GradientFn>,
}

impl fmt::Debug for Constraint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Constraint")
            .field("name", &self.name)
            .field("has_gradient", &self.gradient.is_some())
            .finish()
    }
}

impl Constraint {
    pub fn new(name: impl Into<String>, residual: impl Fn(&[f64]) -> f64 + 'static) -> Self {
        Self { name: name.into(), residual: Box::new(residual), gradient: None }
    }

    pub fn with_gradient(mut self, gradient: impl Fn(&[f64]) -> Vec<f64> + 'static) -> Self {
        self.gradient = Some(Box::new(gradient));
        self
    }

    pub fn eval(&self, x: &[f64]) -> f64 {
        (self.residual)(x)
    }

    pub fn eval_gradient(&self, x: &[f64]) -> Option<Vec<f64>> {
        self.gradient.as_ref().map(|g| g(x))
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LmOptions {
    pub tol: f64,
    pub max_iter: usize,
    pub initial_lambda: f64,
    pub fd_step: f64,
    pub rank_tol: f64,
}

impl Default for LmOptions {
    fn default() -> Self {
        Self { tol: 1e-10, max_iter: 200, initial_lambda: 1e-3, fd_step: 1e-7, rank_tol: 1e-9 }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SolveReport {
    pub converged: bool,
    pub sealed_ok: bool,
    pub iterations: usize,
    pub variable_names: Vec<String>,
    pub constraint_names: Vec<String>,
    pub values: Vec<f64>,
    pub residuals: Vec<f64>,
    pub residual_inf: f64,
    pub residual_l2: f64,
    pub tol: f64,
    pub rank: usize,
    pub dof: usize,
    pub free_variables: Vec<usize>,
    pub active_bounds: Vec<usize>,
    pub redundant_constraints: Vec<usize>,
    pub conflicting_constraints: Vec<usize>,
    pub singular_values: Vec<f64>,
    pub jacobian: Vec<Vec<f64>>,
}

impl SolveReport {
    fn pick<'a>(&self, idx: &[usize], pool: &'a [String]) -> Vec<&'a str> {
        idx.iter().filter_map(|&i| pool.get(i).map(String::as_str)).collect()
    }

    pub fn free_variable_names(&self) -> Vec<&str> {
        self.pick(&self.free_variables, &self.variable_names)
    }

    pub fn redundant_constraint_names(&self) -> Vec<&str> {
        self.pick(&self.redundant_constraints, &self.constraint_names)
    }

    pub fn conflicting_constraint_names(&self) -> Vec<&str> {
        self.pick(&self.conflicting_constraints, &self.constraint_names)
    }

    pub fn to_json(&self) -> String {
        let mut s = format!(
            "{{\"converged\":{},\"sealed_ok\":{},\"iterations\":{},\"residual_inf\":{:e},\"residual_l2\":{:e},\"tol\":{:e},\"rank\":{},\"dof\":{}",
            self.converged, self.sealed_ok, self.iterations, self.residual_inf, self.residual_l2, self.tol, self.rank, self.dof
        );
        let us = |b: &mut String, k: &str, xs: &[usize]| {
            b.push_str(k);
            push_arr(b, xs, |o, v| o.push_str(&v.to_string()));
        };
        let nm = |b: &mut String, k: &str, xs: &[&str]| {
            b.push_str(k);
            push_arr(b, xs, |o, v| { o.push('"'); push_esc(o, v); o.push('"'); });
        };
        s.push_str(",\"variables\":");
        push_named(&mut s, &self.variable_names, &self.values);
        s.push_str(",\"residuals\":");
        push_named(&mut s, &self.constraint_names, &self.residuals);
        us(&mut s, ",\"free_variables\":", &self.free_variables);
        nm(&mut s, ",\"free_variable_names\":", &self.free_variable_names());
        us(&mut s, ",\"active_bounds\":", &self.active_bounds);
        us(&mut s, ",\"redundant_constraints\":", &self.redundant_constraints);
        us(&mut s, ",\"conflicting_constraints\":", &self.conflicting_constraints);
        nm(&mut s, ",\"conflicting_constraint_names\":", &self.conflicting_constraint_names());
        s.push_str(",\"singular_values\":");
        push_arr(&mut s, &self.singular_values, |b, v| b.push_str(&format!("{v:e}")));
        s.push_str(",\"sensitivity\":");
        push_arr(&mut s, &self.jacobian, |b, row| push_arr(b, row, |b2, v| b2.push_str(&format!("{v:e}"))));
        s.push('}');
        s
    }
}

fn push_esc(out: &mut String, s: &str) {
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
}

fn push_arr<T>(out: &mut String, vals: &[T], mut f: impl FnMut(&mut String, &T)) {
    out.push('[');
    for (i, v) in vals.iter().enumerate() {
        if i > 0 { out.push(','); }
        f(out, v);
    }
    out.push(']');
}

fn push_named(out: &mut String, names: &[String], vals: &[f64]) {
    let pairs: Vec<_> = names.iter().zip(vals).collect();
    push_arr(out, &pairs, |b, (n, v)| {
        b.push_str("{\"name\":\"");
        push_esc(b, n);
        b.push_str(&format!("\",\"value\":{v:e}}}"));
    });
}

fn bad(field: &'static str, detail: impl Into<String>) -> SimError {
    SimError::InvalidSpec { field, detail: detail.into() }
}

fn nf(field: &'static str, value: f64) -> SimError {
    SimError::NonFinite { field, value }
}

fn at(v: &[f64], i: usize) -> f64 {
    v.get(i).copied().unwrap_or(0.0)
}

fn put(v: &mut [f64], i: usize, val: f64) {
    if let Some(s) = v.get_mut(i) { *s = val; }
}

fn vnorm(v: &[f64]) -> f64 {
    v.iter().fold(0.0_f64, |a, &x| a.hypot(x))
}

fn vinf(v: &[f64]) -> f64 {
    v.iter().fold(0.0_f64, |a, &x| a.max(x.abs()))
}

#[derive(Clone)]
struct Mat {
    r: usize,
    c: usize,
    d: Vec<f64>,
}

impl Mat {
    fn zeros(r: usize, c: usize) -> Self {
        Self { r, c, d: vec![0.0; r.saturating_mul(c)] }
    }

    fn get(&self, r: usize, c: usize) -> f64 {
        at(&self.d, r * self.c + c)
    }

    fn set(&mut self, r: usize, c: usize, v: f64) {
        put(&mut self.d, r * self.c + c, v);
    }

    fn dot_cols(&self, a: usize, b: usize, start: usize) -> f64 {
        (start..self.r).fold(0.0_f64, |acc, r| self.get(r, a).mul_add(self.get(r, b), acc))
    }

    fn t(&self) -> Self {
        let mut o = Self::zeros(self.c, self.r);
        for r in 0..self.r {
            for c in 0..self.c { o.set(c, r, self.get(r, c)); }
        }
        o
    }

    fn swap_cols(&mut self, a: usize, b: usize) {
        if a == b { return; }
        for r in 0..self.r {
            let (va, vb) = (self.get(r, a), self.get(r, b));
            self.set(r, a, vb);
            self.set(r, b, va);
        }
    }

    fn rows(&self) -> Vec<Vec<f64>> {
        (0..self.r).map(|r| (0..self.c).map(|c| self.get(r, c)).collect()).collect()
    }
}

fn cholesky_solve(a: &Mat, b: &[f64]) -> Option<Vec<f64>> {
    let n = a.r;
    if a.c != n || b.len() != n { return None; }
    let mut l = Mat::zeros(n, n);
    for i in 0..n {
        for j in 0..=i {
            let s = (0..j).fold(a.get(i, j), |acc, k| acc - l.get(i, k) * l.get(j, k));
            if i == j {
                if !s.is_finite() || s <= 1e-30 { return None; }
                l.set(i, j, s.sqrt());
            } else {
                l.set(i, j, s / l.get(j, j));
            }
        }
    }
    let mut y = vec![0.0; n];
    for i in 0..n {
        let v = (0..i).fold(at(b, i), |s, k| s - l.get(i, k) * at(&y, k)) / l.get(i, i);
        if !v.is_finite() { return None; }
        put(&mut y, i, v);
    }
    let mut x = vec![0.0; n];
    for i in (0..n).rev() {
        let v = ((i + 1)..n).fold(at(&y, i), |s, k| s - l.get(k, i) * at(&x, k)) / l.get(i, i);
        if !v.is_finite() { return None; }
        put(&mut x, i, v);
    }
    Some(x)
}

fn svd_left_basis(j: &Mat, rank_tol: f64) -> (Vec<f64>, usize, Vec<Vec<f64>>) {
    let (m, k) = (j.r, j.r.min(j.c));
    let mut w = if m >= j.c {
        j.clone()
    } else {
        let mut p = Mat::zeros(j.c, j.c);
        for r in 0..m {
            for c in 0..j.c { p.set(r, c, j.get(r, c)); }
        }
        p
    };
    let (wm, wn) = (w.r, w.c);
    for _ in 0..80 {
        let mut max_rel = 0.0_f64;
        for p in 0..wn {
            for q in (p + 1)..wn {
                let (a, b, g) = (w.dot_cols(p, p, 0), w.dot_cols(q, q, 0), w.dot_cols(p, q, 0));
                let sc = (a * b).sqrt();
                if sc <= 1e-30 { continue; }
                let rel = g.abs() / sc;
                max_rel = max_rel.max(rel);
                if rel <= 1e-14 { continue; }
                let z = (b - a) / (2.0 * g);
                let t = z.signum() / (z.abs() + z.hypot(1.0));
                let c = 1.0 / t.hypot(1.0);
                let s = c * t;
                for r in 0..wm {
                    let (wp, wq) = (w.get(r, p), w.get(r, q));
                    w.set(r, p, c.mul_add(wp, -s * wq));
                    w.set(r, q, s.mul_add(wp, c * wq));
                }
            }
        }
        if max_rel <= 1e-14 { break; }
    }
    let mut pairs: Vec<(f64, usize)> = (0..wn).map(|c| (w.dot_cols(c, c, 0).sqrt(), c)).collect();
    pairs.sort_by(|a, b| b.0.total_cmp(&a.0));
    let sigmas: Vec<f64> = pairs.iter().take(k).map(|p| p.0).collect();
    let smax = at(&sigmas, 0);
    let thr = rank_tol * smax;
    let rank = if smax == 0.0 { 0 } else { sigmas.iter().filter(|&&s| s > thr).count() };
    let u = pairs
        .into_iter()
        .take(rank)
        .map(|(sig, col)| (0..m).map(|r| if sig > 1e-30 { w.get(r, col) / sig } else { 0.0 }).collect())
        .collect();
    (sigmas, rank, u)
}

fn qr_unpivoted(a_in: &Mat, target_rank: usize) -> Vec<usize> {
    let (m, n) = (a_in.r, a_in.c);
    let mut a = a_in.clone();
    let mut perm: Vec<usize> = (0..n).collect();
    let limit = target_rank.min(m).min(n);
    for k in 0..limit {
        let best = (k..n).fold((k, -1.0_f64), |b, c| {
            let s = a.dot_cols(c, c, k);
            if s > b.1 { (c, s) } else { b }
        });
        if best.1 <= 1e-30 { break; }
        a.swap_cols(k, best.0);
        perm.swap(k, best.0);
        let x0 = a.get(k, k);
        let mut v: Vec<f64> = Vec::with_capacity(m - k);
        v.push(x0 + x0.signum() * best.1.sqrt());
        v.extend(((k + 1)..m).map(|r| a.get(r, k)));
        let vd = v.iter().fold(0.0_f64, |acc, &x| x.mul_add(x, acc));
        if vd <= 1e-30 { continue; }
        let beta = 2.0 / vd;
        for c in k..n {
            let sc = beta * v.iter().enumerate().fold(0.0_f64, |acc, (i, &vi)| vi.mul_add(a.get(k + i, c), acc));
            for (i, &vi) in v.iter().enumerate() { a.set(k + i, c, a.get(k + i, c) - sc * vi); }
        }
    }
    let mut out: Vec<usize> = perm.into_iter().skip(limit).collect();
    out.sort_unstable();
    out
}

fn validate(vars: &[Variable], cs: &[Constraint], opts: &LmOptions) -> Result<(), SimError> {
    if vars.is_empty() { return Err(bad("variables", "empty")); }
    if cs.is_empty() { return Err(bad("constraints", "empty")); }
    for v in vars {
        if !v.init.is_finite() { return Err(nf("variable.init", v.init)); }
        if v.min.is_nan() || v.max.is_nan() { return Err(nf("variable.bounds", f64::NAN)); }
        if v.min > v.max { return Err(bad("variable.bounds", format!("'{}' min > max", v.name))); }
    }
    for (f, v) in [("opts.tol", opts.tol), ("opts.initial_lambda", opts.initial_lambda), ("opts.fd_step", opts.fd_step), ("opts.rank_tol", opts.rank_tol)] {
        if !v.is_finite() { return Err(nf(f, v)); }
        if v <= 0.0 { return Err(bad(f, "must be > 0")); }
    }
    if opts.max_iter == 0 { return Err(bad("opts.max_iter", "must be >= 1")); }
    Ok(())
}

fn eval_res(cs: &[Constraint], x: &[f64]) -> Result<Vec<f64>, SimError> {
    cs.iter().map(|c| {
        let v = c.eval(x);
        if v.is_finite() { Ok(v) } else { Err(nf("residual", v)) }
    }).collect()
}

fn shift(c: &Constraint, xw: &mut [f64], col: usize, orig: f64, val: f64) -> f64 {
    put(xw, col, val);
    let out = c.eval(xw);
    put(xw, col, orig);
    out
}

fn eval_jac(cs: &[Constraint], vars: &[Variable], x: &[f64], rc: &[f64], fd: f64) -> Result<Mat, SimError> {
    let (m, n) = (cs.len(), vars.len());
    let (mut j, mut xw) = (Mat::zeros(m, n), x.to_vec());
    for (i, c) in cs.iter().enumerate() {
        if let Some(g) = c.eval_gradient(x) {
            if g.len() != n { return Err(bad("constraint.gradient", format!("'{}' len != {n}", c.name))); }
            for (col, &dv) in g.iter().enumerate() {
                if !dv.is_finite() { return Err(nf("jacobian", dv)); }
                j.set(i, col, dv);
            }
            continue;
        }
        let r0 = at(rc, i);
        for (col, v) in vars.iter().enumerate() {
            let xj = at(x, col);
            let h = fd * xj.abs().max(1.0);
            let (hi, lo) = ((v.max - xj).min(h), (xj - v.min).min(h));
            let dv = if hi >= h && lo >= h {
                (shift(c, &mut xw, col, xj, xj + h) - shift(c, &mut xw, col, xj, xj - h)) / (2.0 * h)
            } else if hi >= lo && hi > 0.0 {
                (shift(c, &mut xw, col, xj, xj + hi) - r0) / hi
            } else if lo > 0.0 {
                (r0 - shift(c, &mut xw, col, xj, xj - lo)) / lo
            } else { 0.0 };
            if !dv.is_finite() { return Err(nf("jacobian", dv)); }
            j.set(i, col, dv);
        }
    }
    Ok(j)
}

fn normal_eq(j: &Mat, r: &[f64]) -> (Mat, Vec<f64>) {
    let n = j.c;
    let mut h = Mat::zeros(n, n);
    let mut g = vec![0.0; n];
    for c1 in 0..n {
        put(&mut g, c1, (0..j.r).fold(0.0_f64, |a, row| j.get(row, c1).mul_add(at(r, row), a)));
        for c2 in c1..n {
            let v = j.dot_cols(c1, c2, 0);
            h.set(c1, c2, v);
            h.set(c2, c1, v);
        }
    }
    (h, g)
}

fn active_bounds(x: &[f64], vars: &[Variable], g: &[f64]) -> Vec<usize> {
    vars.iter().enumerate().filter_map(|(i, v)| {
        let (xj, gj) = (at(x, i), at(g, i));
        let eps = RESIDUAL_FLOOR * xj.abs().max(1.0);
        let lo = v.min.is_finite() && xj <= v.min + eps && gj > 0.0;
        let hi = v.max.is_finite() && xj >= v.max - eps && gj < 0.0;
        (v.min == v.max || lo || hi).then_some(i)
    }).collect()
}

fn damped_step(h: &Mat, g: &[f64], act: &[usize], lam: f64) -> Option<Vec<f64>> {
    let free: Vec<usize> = (0..h.r).filter(|i| !act.contains(i)).collect();
    if free.is_empty() { return None; }
    let mut a = Mat::zeros(free.len(), free.len());
    let rhs: Vec<f64> = free.iter().map(|&fi| -at(g, fi)).collect();
    for (ri, &fi) in free.iter().enumerate() {
        for (ci, &fj) in free.iter().enumerate() {
            let v = h.get(fi, fj);
            a.set(ri, ci, if ri == ci { v + lam * v.max(0.0) + lam } else { v });
        }
    }
    let df = cholesky_solve(&a, &rhs)?;
    let mut dx = vec![0.0; h.r];
    for (&fi, v) in free.iter().zip(df) { put(&mut dx, fi, v); }
    Some(dx)
}

fn isolate_conflicts(r: &[f64], j: &Mat, act: &[usize], tol: f64, rank_tol: f64) -> Vec<usize> {
    let mut jf = j.clone();
    for &c in act {
        for row in 0..jf.r { jf.set(row, c, 0.0); }
    }
    let mut rp = r.to_vec();
    for u in svd_left_basis(&jf, rank_tol).2 {
        let dot = u.iter().zip(r).fold(0.0_f64, |a, (&ui, &ri)| ui.mul_add(ri, a));
        for (s, &ui) in rp.iter_mut().zip(&u) { *s -= dot * ui; }
    }
    let pi = vinf(&rp);
    let (m, thr) = if pi > tol { (rp, (tol * 0.5).max(pi * 1e-9)) } else { (r.to_vec(), tol) };
    m.iter().enumerate().filter_map(|(i, &v)| (v.abs() > thr).then_some(i)).collect()
}

pub fn solve_lm(vars: &[Variable], cs: &[Constraint], opts: &LmOptions) -> Result<SolveReport, SimError> {
    validate(vars, cs, opts)?;
    let mut x: Vec<f64> = vars.iter().map(|v| v.init.clamp(v.min, v.max)).collect();
    let mut r = eval_res(cs, &x)?;
    let (mut r_inf, mut r_l2) = (vinf(&r), vnorm(&r));
    let (mut lam, mut iter) = (opts.initial_lambda, 0usize);
    while iter < opts.max_iter && r_inf > opts.tol {
        iter += 1;
        let j = eval_jac(cs, vars, &x, &r, opts.fd_step)?;
        let (h, g) = normal_eq(&j, &r);
        let act = active_bounds(&x, vars, &g);
        let (mut ok, mut stop, mut tl) = (false, false, lam);
        for _ in 0..24 {
            let Some(dx) = damped_step(&h, &g, &act, tl) else { stop = true; break };
            let xc: Vec<f64> = x.iter().zip(&dx).zip(vars).map(|((&xi, &di), v)| (xi + di).clamp(v.min, v.max)).collect();
            let step = xc.iter().zip(&x).fold(0.0_f64, |a, (&p, &q)| a.max((p - q).abs()));
            if step == 0.0 { stop = true; break }
            if let Ok(rc) = eval_res(cs, &xc) {
                let lc = vnorm(&rc);
                let gain = 0.5 * r.iter().zip(&rc).fold(0.0_f64, |a, (&ri, &rci)| (ri - rci).mul_add(ri + rci, a));
                if gain > 0.0 {
                    let xs = vinf(&x).max(1.0);
                    (x, r, r_l2, lam, ok) = (xc, rc, lc, (tl * 0.25).max(1e-14), true);
                    r_inf = vinf(&r);
                    stop = gain <= 1e-15 * (0.5 * lc * lc).max(1.0) && step <= 1e-14 * xs;
                    break;
                }
            }
            tl = (tl * 4.0).min(1e16);
            if tl >= 1e16 { stop = true; break }
        }
        if !ok || stop { break; }
    }
    let jf = eval_jac(cs, vars, &x, &r, opts.fd_step)?;
    let (_, gf) = normal_eq(&jf, &r);
    let act = active_bounds(&x, vars, &gf);
    let (singular_values, rank, _) = svd_left_basis(&jf, opts.rank_tol);
    let converged = r_inf <= opts.tol;
    let conflicting_constraints = if converged { Vec::new() } else { isolate_conflicts(&r, &jf, &act, opts.tol, opts.rank_tol) };
    Ok(SolveReport {
        converged,
        sealed_ok: converged && conflicting_constraints.is_empty(),
        iterations: iter,
        variable_names: vars.iter().map(|v| v.name.clone()).collect(),
        constraint_names: cs.iter().map(|c| c.name.clone()).collect(),
        values: x,
        residuals: r,
        residual_inf: r_inf,
        residual_l2: r_l2,
        tol: opts.tol,
        rank,
        dof: vars.len().saturating_sub(rank),
        free_variables: qr_unpivoted(&jf, rank),
        redundant_constraints: qr_unpivoted(&jf.t(), rank),
        active_bounds: act,
        conflicting_constraints,
        singular_values,
        jacobian: jf.rows(),
    })
}
