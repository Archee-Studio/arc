use crate::back::solve::error::SolveError;
use crate::back::solve::linear::solve_linear_system;
use crate::back::solve::sketch2d::eval::{Layout, eval_sys, rows_of};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PtId(pub usize);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CircleId(pub usize);

#[derive(Clone, Debug, PartialEq)]
pub struct SketchPoint {
    pub x: f64,
    pub y: f64,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LineSeg {
    pub p0: PtId,
    pub p1: PtId,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Circle2 {
    pub center: PtId,
    pub radius: f64,
    pub radius_fixed: bool,
    pub name: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SketchConstraint {
    FixPoint { pt: PtId, x: f64, y: f64 },
    Coincident { a: PtId, b: PtId },
    Horizontal { a: PtId, b: PtId },
    Vertical { a: PtId, b: PtId },
    Distance { a: PtId, b: PtId, dist: f64 },
    HorizontalDist { a: PtId, b: PtId, dx: f64 },
    VerticalDist { a: PtId, b: PtId, dy: f64 },
    PointOnLine { pt: PtId, line_a: PtId, line_b: PtId },
    Parallel { a0: PtId, a1: PtId, b0: PtId, b1: PtId },
    Perpendicular { a0: PtId, a1: PtId, b0: PtId, b1: PtId },
    EqualLength { a0: PtId, a1: PtId, b0: PtId, b1: PtId },
    Midpoint { mid: PtId, a: PtId, b: PtId },
    Concentric { c1: CircleId, c2: CircleId },
    CircleRadius { c: CircleId, r: f64 },
    SymmetricX { a: PtId, b: PtId, axis_x: f64 },
    SymmetricY { a: PtId, b: PtId, axis_y: f64 },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ParametricSketch2D {
    pub points: Vec<SketchPoint>,
    pub lines: Vec<LineSeg>,
    pub circles: Vec<Circle2>,
    pub constraints: Vec<SketchConstraint>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SketchSolveReport {
    pub converged: bool,
    pub iterations: usize,
    pub max_residual: f64,
    pub dof_estimate: i32,
    pub overconstrained: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sketch2DSolver {
    pub max_iters: usize,
    pub tol: f64,
}

impl Default for Sketch2DSolver {
    fn default() -> Self {
        Self {
            max_iters: 200,
            tol: 1e-10,
        }
    }
}

impl Sketch2DSolver {
    #[must_use]
    pub const fn new(max_iters: usize, tol: f64) -> Self {
        Self { max_iters, tol }
    }

    pub fn solve(&self, sketch: &mut ParametricSketch2D) -> Result<SketchSolveReport, SolveError> {
        solve_parametric_sketch(sketch, self.max_iters, self.tol)
    }
}

impl ParametricSketch2D {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            points: Vec::new(),
            lines: Vec::new(),
            circles: Vec::new(),
            constraints: Vec::new(),
        }
    }

    pub fn add_point(&mut self, name: impl Into<String>, x: f64, y: f64) -> Result<PtId, SolveError> {
        let name = non_empty(name.into())?;
        check_finite(x)?;
        check_finite(y)?;
        let id = PtId(self.points.len());
        self.points.push(SketchPoint { x, y, name });
        Ok(id)
    }

    pub fn add_line(&mut self, name: impl Into<String>, p0: PtId, p1: PtId) -> Result<usize, SolveError> {
        let name = non_empty(name.into())?;
        self.check_pts(&[p0, p1])?;
        let idx = self.lines.len();
        self.lines.push(LineSeg { p0, p1, name });
        Ok(idx)
    }

    pub fn add_circle(
        &mut self,
        name: impl Into<String>,
        center: PtId,
        radius: f64,
        radius_fixed: bool,
    ) -> Result<CircleId, SolveError> {
        let name = non_empty(name.into())?;
        self.check_pts(&[center])?;
        check_non_neg(radius)?;
        let id = CircleId(self.circles.len());
        self.circles.push(Circle2 {
            center,
            radius,
            radius_fixed,
            name,
        });
        Ok(id)
    }

    pub fn add_constraint(&mut self, constraint: SketchConstraint) -> Result<usize, SolveError> {
        self.validate(&constraint)?;
        let idx = self.constraints.len();
        self.constraints.push(constraint);
        Ok(idx)
    }

    pub fn set_dimension(&mut self, constraint_index: usize, new_value: f64) -> Result<(), SolveError> {
        use SketchConstraint as C;
        check_finite(new_value)?;
        let slot = self
            .constraints
            .get_mut(constraint_index)
            .ok_or_else(|| SolveError::Codec(format!("invalid constraint index {constraint_index}")))?;
        match slot {
            C::Distance { dist, .. } => {
                check_non_neg(new_value)?;
                *dist = new_value;
            }
            C::HorizontalDist { dx, .. } => *dx = new_value,
            C::VerticalDist { dy, .. } => *dy = new_value,
            C::CircleRadius { r, .. } => {
                check_non_neg(new_value)?;
                *r = new_value;
            }
            C::SymmetricX { axis_x, .. } => *axis_x = new_value,
            C::SymmetricY { axis_y, .. } => *axis_y = new_value,
            _ => {
                return Err(SolveError::Codec(format!(
                    "constraint {constraint_index} not dimensional"
                )));
            }
        }
        Ok(())
    }

    #[must_use]
    pub fn point(&self, id: PtId) -> Option<&SketchPoint> {
        self.points.get(id.0)
    }

    #[must_use]
    pub fn circle(&self, id: CircleId) -> Option<&Circle2> {
        self.circles.get(id.0)
    }

    #[must_use]
    pub fn line(&self, index: usize) -> Option<&LineSeg> {
        self.lines.get(index)
    }

    fn check_pts(&self, ids: &[PtId]) -> Result<(), SolveError> {
        for &id in ids {
            if id.0 >= self.points.len() {
                return Err(SolveError::InvalidPointIndex { index: id.0 });
            }
        }
        Ok(())
    }

    fn check_circle(&self, id: CircleId) -> Result<(), SolveError> {
        if id.0 >= self.circles.len() {
            return Err(SolveError::Codec(format!("invalid circle index {}", id.0)));
        }
        Ok(())
    }

    fn validate(&self, c: &SketchConstraint) -> Result<(), SolveError> {
        use SketchConstraint as C;
        match *c {
            C::FixPoint { pt, x, y } => {
                self.check_pts(&[pt])?;
                check_finite(x)?;
                check_finite(y)
            }
            C::Coincident { a, b } | C::Horizontal { a, b } | C::Vertical { a, b } => {
                self.check_pts(&[a, b])
            }
            C::Distance { a, b, dist } => {
                self.check_pts(&[a, b])?;
                check_non_neg(dist)
            }
            C::HorizontalDist { a, b, dx } => {
                self.check_pts(&[a, b])?;
                check_finite(dx)
            }
            C::VerticalDist { a, b, dy } => {
                self.check_pts(&[a, b])?;
                check_finite(dy)
            }
            C::PointOnLine { pt, line_a, line_b } | C::Midpoint { mid: pt, a: line_a, b: line_b } => {
                self.check_pts(&[pt, line_a, line_b])
            }
            C::Parallel { a0, a1, b0, b1 }
            | C::Perpendicular { a0, a1, b0, b1 }
            | C::EqualLength { a0, a1, b0, b1 } => self.check_pts(&[a0, a1, b0, b1]),
            C::Concentric { c1, c2 } => {
                self.check_circle(c1)?;
                self.check_circle(c2)
            }
            C::CircleRadius { c, r } => {
                self.check_circle(c)?;
                check_non_neg(r)
            }
            C::SymmetricX { a, b, axis_x: v } | C::SymmetricY { a, b, axis_y: v } => {
                self.check_pts(&[a, b])?;
                check_finite(v)
            }
        }
    }
}

fn non_empty(s: String) -> Result<String, SolveError> {
    if s.is_empty() {
        Err(SolveError::EmptyName)
    } else {
        Ok(s)
    }
}

fn check_finite(v: f64) -> Result<(), SolveError> {
    if v.is_finite() {
        Ok(())
    } else {
        Err(SolveError::NonFiniteGcsInput)
    }
}

fn check_non_neg(v: f64) -> Result<(), SolveError> {
    check_finite(v)?;
    if v < 0.0 {
        Err(SolveError::NegativeDistance { dist: v })
    } else {
        Ok(())
    }
}

fn stats(res: &[f64]) -> (f64, f64) {
    res.iter().fold((0.0_f64, 0.0_f64), |(m, c), &r| {
        let mag = r.abs();
        let next_m = if !mag.is_finite() || m.is_nan() {
            f64::NAN
        } else {
            m.max(mag)
        };
        (next_m, c + 0.5 * r * r)
    })
}

fn jac_rank(jac: &[f64], rows: usize, cols: usize) -> usize {
    let mut w = jac.to_vec();
    let max_a = w.iter().fold(0.0_f64, |m, &v| m.max(v.abs()));
    if rows == 0 || cols == 0 || !max_a.is_finite() || max_a == 0.0 {
        return 0;
    }
    let tol = 1e-10 * max_a.max(1.0);
    let mut rk = 0_usize;
    while rk < rows.min(cols) {
        let (mut br, mut bc, mut bv) = (rk, rk, 0.0_f64);
        for r in rk..rows {
            for c in rk..cols {
                let v = w
                    .get(r.saturating_mul(cols).saturating_add(c))
                    .map_or(0.0, |x| x.abs());
                if v > bv {
                    (br, bc, bv) = (r, c, v);
                }
            }
        }
        if bv <= tol {
            break;
        }
        for c in rk..cols {
            w.swap(
                rk.saturating_mul(cols).saturating_add(c),
                br.saturating_mul(cols).saturating_add(c),
            );
        }
        for r in rk..rows {
            w.swap(
                r.saturating_mul(cols).saturating_add(rk),
                r.saturating_mul(cols).saturating_add(bc),
            );
        }
        let piv = w
            .get(rk.saturating_mul(cols).saturating_add(rk))
            .copied()
            .unwrap_or(0.0);
        if piv.abs() <= tol {
            break;
        }
        for r in rk.saturating_add(1)..rows {
            let rb = r.saturating_mul(cols);
            let lead = w.get(rb.saturating_add(rk)).copied().unwrap_or(0.0);
            if lead == 0.0 {
                continue;
            }
            let f = lead / piv;
            if let Some(s) = w.get_mut(rb.saturating_add(rk)) {
                *s = 0.0;
            }
            for c in rk.saturating_add(1)..cols {
                let pv = w
                    .get(rk.saturating_mul(cols).saturating_add(c))
                    .copied()
                    .unwrap_or(0.0);
                if let Some(s) = w.get_mut(rb.saturating_add(c)) {
                    *s -= f * pv;
                }
            }
        }
        rk = rk.saturating_add(1);
    }
    rk
}

fn report(
    converged: bool,
    iterations: usize,
    max_residual: f64,
    nv: usize,
    nr: usize,
    jac: &[f64],
) -> SketchSolveReport {
    let rk = jac_rank(jac, nr, nv);
    let dof = i32::try_from(nv)
        .unwrap_or(i32::MAX)
        .saturating_sub(i32::try_from(rk).unwrap_or(i32::MAX));
    SketchSolveReport {
        converged,
        iterations,
        max_residual,
        dof_estimate: dof,
        overconstrained: nr > rk,
    }
}

pub fn solve_parametric_sketch(
    sketch: &mut ParametricSketch2D,
    max_iters: usize,
    tol: f64,
) -> Result<SketchSolveReport, SolveError> {
    if !tol.is_finite() || tol <= 0.0 {
        return Err(SolveError::InvalidTolerance { tol });
    }
    if max_iters == 0 {
        return Err(SolveError::InvalidMaxIter);
    }
    if sketch.constraints.is_empty() {
        return Err(SolveError::EmptyGcs);
    }
    for c in &sketch.constraints {
        sketch.validate(c)?;
    }

    let lay = Layout::new(sketch);
    let nv = lay.nv;
    let nr = sketch.constraints.iter().map(rows_of).sum::<usize>();
    let mut u = lay.pack(sketch);
    let mut jac = vec![0.0_f64; nr.saturating_mul(nv)];
    let mut jtj = vec![0.0_f64; nv.saturating_mul(nv)];
    let mut rhs = vec![0.0_f64; nv];

    if nv == 0 {
        let (mx, _) = stats(&eval_sys(&sketch.constraints, &lay, &u, nr, None)?);
        return Ok(report(mx.is_finite() && mx <= tol, 0, mx, 0, nr, &jac));
    }

    let (mut lambda, mut last_mx, mut last_it) = (1e-3_f64, 0.0_f64, 0_usize);
    for it in 0..=max_iters {
        let res = eval_sys(&sketch.constraints, &lay, &u, nr, Some(&mut jac))?;
        let (mx, cost) = stats(&res);
        (last_mx, last_it) = (mx, it);
        if mx.is_finite() && mx <= tol {
            lay.unpack(&u, sketch);
            return Ok(report(true, it, mx, nv, nr, &jac));
        }
        if it == max_iters {
            break;
        }

        jtj.fill(0.0);
        rhs.fill(0.0);
        for row in 0..nr {
            let rv = res.get(row).copied().unwrap_or(0.0);
            let rb = row.saturating_mul(nv);
            for c1 in 0..nv {
                let j1 = jac.get(rb.saturating_add(c1)).copied().unwrap_or(0.0);
                if j1 == 0.0 {
                    continue;
                }
                if let Some(s) = rhs.get_mut(c1) {
                    *s -= j1 * rv;
                }
                for c2 in 0..nv {
                    let j2 = jac.get(rb.saturating_add(c2)).copied().unwrap_or(0.0);
                    if j2 != 0.0
                        && let Some(s) = jtj.get_mut(c1.saturating_mul(nv).saturating_add(c2))
                    {
                        *s += j1 * j2;
                    }
                }
            }
        }

        let (mut accepted, mut stag) = (false, false);
        for _ in 0..20 {
            let (mut a, mut b) = (jtj.clone(), rhs.clone());
            for k in 0..nv {
                if let Some(s) = a.get_mut(k.saturating_mul(nv).saturating_add(k)) {
                    *s += lambda * s.abs().max(1.0);
                }
            }
            let Ok(step) = solve_linear_system(nv, &mut a, &mut b) else {
                lambda = (lambda * 10.0).min(1e14);
                continue;
            };
            let mut trial = Vec::with_capacity(nv);
            let mut mdx = 0.0_f64;
            for (&uk, &dk) in u.iter().zip(step.iter()) {
                mdx = mdx.max(dk.abs());
                trial.push(uk + dk);
            }
            let Ok(tres) = eval_sys(&sketch.constraints, &lay, &trial, nr, None) else {
                lambda = (lambda * 10.0).min(1e14);
                continue;
            };
            let (tmx, tcost) = stats(&tres);
            if tcost.is_finite() && tcost < cost {
                (u, last_mx, lambda, accepted) = (trial, tmx, (lambda * 0.3).max(1e-12), true);
                stag = mdx < 1e-14 && (cost - tcost) <= 1e-24 * cost.max(1.0);
                break;
            }
            lambda = (lambda * 5.0).min(1e14);
        }
        if !accepted || stag {
            let _ = eval_sys(&sketch.constraints, &lay, &u, nr, Some(&mut jac))?;
            lay.unpack(&u, sketch);
            return Ok(report(
                last_mx.is_finite() && last_mx <= tol,
                it.saturating_add(1),
                last_mx,
                nv,
                nr,
                &jac,
            ));
        }
    }
    let _ = eval_sys(&sketch.constraints, &lay, &u, nr, Some(&mut jac))?;
    lay.unpack(&u, sketch);
    Ok(report(
        last_mx.is_finite() && last_mx <= tol,
        last_it,
        last_mx,
        nv,
        nr,
        &jac,
    ))
}
