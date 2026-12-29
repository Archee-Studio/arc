use std::collections::BTreeSet;

use arc_kernel::math::{Dual, MathError};

use crate::back::solve::error::SolveError;
use crate::back::solve::linear::{LinearError, solve_linear_system};

#[derive(Clone, Debug, PartialEq)]
pub struct Point2D {
    pub name: String,
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GcsConstraint {
    Fixed { point: usize, x: f64, y: f64 },
    Distance { a: usize, b: usize, dist: f64 },
    Horizontal { a: usize, b: usize },
    Vertical { a: usize, b: usize },
    Coincident { a: usize, b: usize },
}

#[derive(Clone, Debug, PartialEq)]
pub struct GcsSolution {
    pub points: Vec<Point2D>,
    pub iterations: usize,
    pub max_residual: f64,
}

impl GcsSolution {
    #[must_use]
    pub fn point(&self, name: &str) -> Option<&Point2D> {
        self.points.iter().find(|p| p.name == name)
    }
}

#[derive(Clone, Debug, Default)]
pub struct Gcs2D {
    points: Vec<Point2D>,
    names: BTreeSet<String>,
    constraints: Vec<GcsConstraint>,
}

impl Gcs2D {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            points: Vec::new(),
            names: BTreeSet::new(),
            constraints: Vec::new(),
        }
    }

    pub fn add_point(&mut self, name: impl Into<String>, x: f64, y: f64) -> Result<usize, SolveError> {
        let name = name.into();
        if name.is_empty() {
            return Err(SolveError::EmptyName);
        }
        if !x.is_finite() || !y.is_finite() {
            return Err(SolveError::NonFiniteGcsInput);
        }
        if !self.names.insert(name.clone()) {
            return Err(SolveError::DuplicatePoint { name });
        }
        let idx = self.points.len();
        self.points.push(Point2D { name, x, y });
        Ok(idx)
    }

    fn check_point(&self, index: usize) -> Result<(), SolveError> {
        if index >= self.points.len() {
            return Err(SolveError::InvalidPointIndex { index });
        }
        Ok(())
    }

    pub fn fix(&mut self, point: usize, x: f64, y: f64) -> Result<&mut Self, SolveError> {
        self.check_point(point)?;
        if !x.is_finite() || !y.is_finite() {
            return Err(SolveError::NonFiniteGcsInput);
        }
        self.constraints.push(GcsConstraint::Fixed { point, x, y });
        Ok(self)
    }

    pub fn distance(&mut self, a: usize, b: usize, dist: f64) -> Result<&mut Self, SolveError> {
        self.check_point(a)?;
        self.check_point(b)?;
        if !dist.is_finite() {
            return Err(SolveError::NonFiniteGcsInput);
        }
        if dist < 0.0 {
            return Err(SolveError::NegativeDistance { dist });
        }
        self.constraints.push(GcsConstraint::Distance { a, b, dist });
        Ok(self)
    }

    pub fn horizontal(&mut self, a: usize, b: usize) -> Result<&mut Self, SolveError> {
        self.check_point(a)?;
        self.check_point(b)?;
        self.constraints.push(GcsConstraint::Horizontal { a, b });
        Ok(self)
    }

    pub fn vertical(&mut self, a: usize, b: usize) -> Result<&mut Self, SolveError> {
        self.check_point(a)?;
        self.check_point(b)?;
        self.constraints.push(GcsConstraint::Vertical { a, b });
        Ok(self)
    }

    pub fn coincident(&mut self, a: usize, b: usize) -> Result<&mut Self, SolveError> {
        self.check_point(a)?;
        self.check_point(b)?;
        self.constraints.push(GcsConstraint::Coincident { a, b });
        Ok(self)
    }

    pub fn solve(&self) -> Result<GcsSolution, SolveError> {
        self.solve_with_config(1e-9, 200)
    }

    pub fn solve_with_config(&self, tol: f64, max_iter: usize) -> Result<GcsSolution, SolveError> {
        if !tol.is_finite() || tol <= 0.0 {
            return Err(SolveError::InvalidTolerance { tol });
        }
        if max_iter == 0 {
            return Err(SolveError::InvalidMaxIter);
        }
        if self.constraints.is_empty() {
            return Err(SolveError::EmptyGcs);
        }

        let n_vars = self.points.len().saturating_mul(2);
        let mut u = Vec::with_capacity(n_vars);
        for p in &self.points {
            u.push(p.x);
            u.push(p.y);
        }

        let n_rows = self
            .constraints
            .iter()
            .map(|c| match c {
                GcsConstraint::Fixed { .. } | GcsConstraint::Coincident { .. } => 2_usize,
                GcsConstraint::Distance { .. }
                | GcsConstraint::Horizontal { .. }
                | GcsConstraint::Vertical { .. } => 1_usize,
            })
            .sum::<usize>();

        let mut lambda = 1e-3_f64;
        let mut last_max_res = 0.0_f64;

        for iter in 0..=max_iter {
            let residuals = eval_constraints(&self.constraints, &u)?;
            let mut max_res = 0.0_f64;
            let mut cost = 0.0_f64;
            for &r in &residuals {
                let mag = r.abs();
                if !mag.is_finite() {
                    return Err(SolveError::NonFiniteGcsInput);
                }
                if mag > max_res {
                    max_res = mag;
                }
                cost += 0.5 * r * r;
            }
            if !cost.is_finite() {
                return Err(SolveError::NonFiniteGcsInput);
            }
            last_max_res = max_res;
            if max_res <= tol {
                return Ok(build_solution(&self.points, &u, iter, max_res));
            }
            if iter == max_iter {
                break;
            }

            let jac = build_jacobian(&self.constraints, &u, n_rows, n_vars)?;
            let mut jtj = vec![0.0_f64; n_vars.saturating_mul(n_vars)];
            let mut rhs = vec![0.0_f64; n_vars];

            for row in 0..n_rows {
                let r_val = *residuals.get(row).unwrap_or(&0.0);
                for c1 in 0..n_vars {
                    let j1 = *jac.get(row.saturating_mul(n_vars).saturating_add(c1)).unwrap_or(&0.0);
                    if j1 == 0.0 {
                        continue;
                    }
                    if let Some(slot) = rhs.get_mut(c1) {
                        *slot -= j1 * r_val;
                    }
                    for c2 in 0..n_vars {
                        let j2 = *jac
                            .get(row.saturating_mul(n_vars).saturating_add(c2))
                            .unwrap_or(&0.0);
                        if j2 == 0.0 {
                            continue;
                        }
                        if let Some(slot) =
                            jtj.get_mut(c1.saturating_mul(n_vars).saturating_add(c2))
                        {
                            *slot += j1 * j2;
                        }
                    }
                }
            }

            let mut accepted = false;
            for _attempt in 0..16 {
                let mut a_mat = jtj.clone();
                let mut b_vec = rhs.clone();
                for k in 0..n_vars {
                    let diag_idx = k.saturating_mul(n_vars).saturating_add(k);
                    if let Some(slot) = a_mat.get_mut(diag_idx) {
                        let scale = slot.abs().max(1.0);
                        *slot += lambda * scale;
                    }
                }
                let step = match solve_linear_system(n_vars, &mut a_mat, &mut b_vec) {
                    Ok(s) => s,
                    Err(LinearError::Singular | LinearError::NonFinite | LinearError::DimensionMismatch) => {
                        lambda = (lambda * 10.0).min(1e12);
                        continue;
                    }
                };
                let mut trial = Vec::with_capacity(n_vars);
                for (uk, dk) in u.iter().zip(step.iter()) {
                    trial.push(uk + dk);
                }
                let Ok(trial_res) = eval_constraints(&self.constraints, &trial) else {
                    lambda = (lambda * 10.0).min(1e12);
                    continue;
                };
                let trial_cost: f64 = trial_res.iter().map(|&r| 0.5 * r * r).sum();
                if trial_cost.is_finite() && trial_cost < cost {
                    u = trial;
                    lambda = (lambda * 0.3).max(1e-12);
                    accepted = true;
                    break;
                }
                lambda = (lambda * 5.0).min(1e12);
            }
            if !accepted {
                return Err(SolveError::GcsDidNotConverge {
                    iterations: iter.saturating_add(1),
                    residual: last_max_res,
                });
            }
        }

        Err(SolveError::GcsDidNotConverge {
            iterations: max_iter,
            residual: last_max_res,
        })
    }
}

fn coord(u: &[f64], point: usize, axis: usize) -> Result<f64, MathError> {
    let idx = point.saturating_mul(2).saturating_add(axis);
    u.get(idx).copied().ok_or(MathError::GraphIndexOutOfBounds {
        index: idx,
        limit: u.len(),
    })
}

fn coord_dual(u: &[f64], point: usize, axis: usize, seed_col: Option<usize>) -> Result<Dual, MathError> {
    let idx = point.saturating_mul(2).saturating_add(axis);
    let val = u.get(idx).copied().ok_or(MathError::GraphIndexOutOfBounds {
        index: idx,
        limit: u.len(),
    })?;
    if seed_col == Some(idx) {
        Ok(Dual::var(val))
    } else {
        Ok(Dual::constant(val))
    }
}

fn eval_distance_dual(ax: Dual, ay: Dual, bx: Dual, by: Dual, dist: f64) -> Result<Dual, MathError> {
    let dx = ax - bx;
    let dy = ay - by;
    let d_sq = dx * dx + dy * dy;
    if d_sq.val > 1e-24 {
        Ok(d_sq.sqrt()? - Dual::constant(dist))
    } else {
        Ok(d_sq - Dual::constant(dist * dist))
    }
}

fn eval_constraints(constraints: &[GcsConstraint], u: &[f64]) -> Result<Vec<f64>, MathError> {
    let mut out = Vec::new();
    for c in constraints {
        match *c {
            GcsConstraint::Fixed { point, x, y } => {
                out.push(coord(u, point, 0)? - x);
                out.push(coord(u, point, 1)? - y);
            }
            GcsConstraint::Distance { a, b, dist } => {
                let d = eval_distance_dual(
                    Dual::constant(coord(u, a, 0)?),
                    Dual::constant(coord(u, a, 1)?),
                    Dual::constant(coord(u, b, 0)?),
                    Dual::constant(coord(u, b, 1)?),
                    dist,
                )?;
                out.push(d.val);
            }
            GcsConstraint::Horizontal { a, b } => {
                out.push(coord(u, a, 1)? - coord(u, b, 1)?);
            }
            GcsConstraint::Vertical { a, b } => {
                out.push(coord(u, a, 0)? - coord(u, b, 0)?);
            }
            GcsConstraint::Coincident { a, b } => {
                out.push(coord(u, a, 0)? - coord(u, b, 0)?);
                out.push(coord(u, a, 1)? - coord(u, b, 1)?);
            }
        }
    }
    Ok(out)
}

fn set_jac(jac: &mut [f64], n_vars: usize, row: usize, col: usize, val: f64) {
    if let Some(slot) = jac.get_mut(row.saturating_mul(n_vars).saturating_add(col)) {
        *slot = val;
    }
}

fn build_jacobian(
    constraints: &[GcsConstraint],
    u: &[f64],
    n_rows: usize,
    n_vars: usize,
) -> Result<Vec<f64>, MathError> {
    let mut jac = vec![0.0_f64; n_rows.saturating_mul(n_vars)];
    let mut row = 0_usize;
    for c in constraints {
        match *c {
            GcsConstraint::Fixed { point, .. } => {
                let cx = point.saturating_mul(2);
                let cy = cx.saturating_add(1);
                set_jac(&mut jac, n_vars, row, cx, 1.0);
                set_jac(&mut jac, n_vars, row.saturating_add(1), cy, 1.0);
                row = row.saturating_add(2);
            }
            GcsConstraint::Distance { a, b, dist } => {
                let cols = [
                    a.saturating_mul(2),
                    a.saturating_mul(2).saturating_add(1),
                    b.saturating_mul(2),
                    b.saturating_mul(2).saturating_add(1),
                ];
                for col in cols {
                    let d = eval_distance_dual(
                        coord_dual(u, a, 0, Some(col))?,
                        coord_dual(u, a, 1, Some(col))?,
                        coord_dual(u, b, 0, Some(col))?,
                        coord_dual(u, b, 1, Some(col))?,
                        dist,
                    )?;
                    set_jac(&mut jac, n_vars, row, col, d.der);
                }
                row = row.saturating_add(1);
            }
            GcsConstraint::Horizontal { a, b } => {
                let cay = a.saturating_mul(2).saturating_add(1);
                let cby = b.saturating_mul(2).saturating_add(1);
                for col in [cay, cby] {
                    let d = coord_dual(u, a, 1, Some(col))? - coord_dual(u, b, 1, Some(col))?;
                    set_jac(&mut jac, n_vars, row, col, d.der);
                }
                row = row.saturating_add(1);
            }
            GcsConstraint::Vertical { a, b } => {
                let cax = a.saturating_mul(2);
                let cbx = b.saturating_mul(2);
                for col in [cax, cbx] {
                    let d = coord_dual(u, a, 0, Some(col))? - coord_dual(u, b, 0, Some(col))?;
                    set_jac(&mut jac, n_vars, row, col, d.der);
                }
                row = row.saturating_add(1);
            }
            GcsConstraint::Coincident { a, b } => {
                let cax = a.saturating_mul(2);
                let cbx = b.saturating_mul(2);
                for col in [cax, cbx] {
                    let dx = coord_dual(u, a, 0, Some(col))? - coord_dual(u, b, 0, Some(col))?;
                    set_jac(&mut jac, n_vars, row, col, dx.der);
                }
                let cay = a.saturating_mul(2).saturating_add(1);
                let cby = b.saturating_mul(2).saturating_add(1);
                for col in [cay, cby] {
                    let dy = coord_dual(u, a, 1, Some(col))? - coord_dual(u, b, 1, Some(col))?;
                    set_jac(&mut jac, n_vars, row.saturating_add(1), col, dy.der);
                }
                row = row.saturating_add(2);
            }
        }
    }
    Ok(jac)
}

fn build_solution(points: &[Point2D], u: &[f64], iterations: usize, max_residual: f64) -> GcsSolution {
    let mut solved = Vec::with_capacity(points.len());
    for (idx, p) in points.iter().enumerate() {
        let base = idx.saturating_mul(2);
        let x = *u.get(base).unwrap_or(&p.x);
        let y = *u.get(base.saturating_add(1)).unwrap_or(&p.y);
        solved.push(Point2D {
            name: p.name.clone(),
            x,
            y,
        });
    }
    GcsSolution {
        points: solved,
        iterations,
        max_residual,
    }
}
