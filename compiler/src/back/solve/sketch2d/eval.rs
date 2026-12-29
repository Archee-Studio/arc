use crate::back::solve::error::SolveError;
use crate::back::solve::sketch2d::gcs::{ParametricSketch2D, PtId, SketchConstraint};

pub(crate) struct Layout {
    pub(crate) nv: usize,
    cvars: Vec<Option<usize>>,
    ccenters: Vec<PtId>,
    cradii: Vec<f64>,
}

impl Layout {
    pub(crate) fn new(sk: &ParametricSketch2D) -> Self {
        let mut nv = sk.points.len().saturating_mul(2);
        let mut cvars = Vec::with_capacity(sk.circles.len());
        let mut ccenters = Vec::with_capacity(sk.circles.len());
        let mut cradii = Vec::with_capacity(sk.circles.len());
        for c in &sk.circles {
            ccenters.push(c.center);
            cradii.push(c.radius);
            if c.radius_fixed {
                cvars.push(None);
            } else {
                cvars.push(Some(nv));
                nv = nv.saturating_add(1);
            }
        }
        Self { nv, cvars, ccenters, cradii }
    }

    pub(crate) fn pack(&self, sk: &ParametricSketch2D) -> Vec<f64> {
        let mut u = Vec::with_capacity(self.nv);
        for p in &sk.points {
            u.push(p.x);
            u.push(p.y);
        }
        for c in &sk.circles {
            if !c.radius_fixed {
                u.push(c.radius);
            }
        }
        u
    }

    pub(crate) fn unpack(&self, u: &[f64], sk: &mut ParametricSketch2D) {
        for (i, p) in sk.points.iter_mut().enumerate() {
            let b = i.saturating_mul(2);
            if let Some(&x) = u.get(b) {
                p.x = x;
            }
            if let Some(&y) = u.get(b.saturating_add(1)) {
                p.y = y;
            }
        }
        for (i, c) in sk.circles.iter_mut().enumerate() {
            if let Some(Some(v)) = self.cvars.get(i)
                && let Some(&r) = u.get(*v)
            {
                c.radius = r;
            }
        }
    }
}

pub(crate) fn rows_of(c: &SketchConstraint) -> usize {
    use SketchConstraint as C;
    match c {
        C::FixPoint { .. }
        | C::Coincident { .. }
        | C::Midpoint { .. }
        | C::Concentric { .. }
        | C::SymmetricX { .. }
        | C::SymmetricY { .. } => 2,
        C::Horizontal { .. }
        | C::Vertical { .. }
        | C::Distance { .. }
        | C::HorizontalDist { .. }
        | C::VerticalDist { .. }
        | C::PointOnLine { .. }
        | C::Parallel { .. }
        | C::Perpendicular { .. }
        | C::EqualLength { .. }
        | C::CircleRadius { .. } => 1,
    }
}

struct Jac<'a>(Option<&'a mut [f64]>, usize);

impl Jac<'_> {
    fn clear(&mut self) {
        if let Some(j) = self.0.as_deref_mut() {
            j.fill(0.0);
        }
    }

    fn add(&mut self, r: usize, c: usize, d: f64) {
        if let Some(j) = self.0.as_deref_mut()
            && let Some(idx) = r.checked_mul(self.1).and_then(|b| b.checked_add(c))
            && let Some(s) = j.get_mut(idx)
        {
            *s += d;
        }
    }

    fn pt(&mut self, r: usize, p: PtId, dx: f64, dy: f64) {
        let b = p.0.saturating_mul(2);
        self.add(r, b, dx);
        self.add(r, b.saturating_add(1), dy);
    }

    fn pair(&mut self, r: usize, q: (PtId, PtId, PtId, PtId), du: (f64, f64), dv: (f64, f64)) {
        self.pt(r, q.0, -du.0, -du.1);
        self.pt(r, q.1, du.0, du.1);
        self.pt(r, q.2, -dv.0, -dv.1);
        self.pt(r, q.3, dv.0, dv.1);
    }
}

fn xy(u: &[f64], pt: PtId) -> Result<(f64, f64), SolveError> {
    let b = pt.0.saturating_mul(2);
    let e = SolveError::InvalidPointIndex { index: pt.0 };
    Ok((
        u.get(b).copied().ok_or_else(|| e.clone())?,
        u.get(b.saturating_add(1)).copied().ok_or(e)?,
    ))
}

fn seg2(u: &[f64], q: (PtId, PtId, PtId, PtId)) -> Result<(f64, f64, f64, f64), SolveError> {
    let ((x0, y0), (x1, y1), (x2, y2), (x3, y3)) =
        (xy(u, q.0)?, xy(u, q.1)?, xy(u, q.2)?, xy(u, q.3)?);
    Ok((x1 - x0, y1 - y0, x3 - x2, y3 - y2))
}

pub(crate) fn eval_sys(
    cs: &[SketchConstraint],
    lay: &Layout,
    u: &[f64],
    nr: usize,
    jo: Option<&mut [f64]>,
) -> Result<Vec<f64>, SolveError> {
    use SketchConstraint as C;
    let mut res = Vec::with_capacity(nr);
    let mut jac = Jac(jo, lay.nv);
    jac.clear();
    for c in cs {
        let r0 = res.len();
        let r1 = r0.saturating_add(1);
        match *c {
            C::FixPoint { pt, x, y } => {
                let (px, py) = xy(u, pt)?;
                res.push(px - x);
                res.push(py - y);
                jac.pt(r0, pt, 1.0, 0.0);
                jac.pt(r1, pt, 0.0, 1.0);
            }
            C::Coincident { a, b } => {
                let ((ax, ay), (bx, by)) = (xy(u, a)?, xy(u, b)?);
                res.push(ax - bx);
                res.push(ay - by);
                jac.pt(r0, a, 1.0, 0.0);
                jac.pt(r0, b, -1.0, 0.0);
                jac.pt(r1, a, 0.0, 1.0);
                jac.pt(r1, b, 0.0, -1.0);
            }
            C::Horizontal { a, b } => {
                res.push(xy(u, a)?.1 - xy(u, b)?.1);
                jac.pt(r0, a, 0.0, 1.0);
                jac.pt(r0, b, 0.0, -1.0);
            }
            C::Vertical { a, b } => {
                res.push(xy(u, a)?.0 - xy(u, b)?.0);
                jac.pt(r0, a, 1.0, 0.0);
                jac.pt(r0, b, -1.0, 0.0);
            }
            C::HorizontalDist { a, b, dx } => {
                res.push(xy(u, b)?.0 - xy(u, a)?.0 - dx);
                jac.pt(r0, a, -1.0, 0.0);
                jac.pt(r0, b, 1.0, 0.0);
            }
            C::VerticalDist { a, b, dy } => {
                res.push(xy(u, b)?.1 - xy(u, a)?.1 - dy);
                jac.pt(r0, a, 0.0, -1.0);
                jac.pt(r0, b, 0.0, 1.0);
            }
            C::Distance { a, b, dist } => {
                let ((ax, ay), (bx, by)) = (xy(u, a)?, xy(u, b)?);
                let (dx, dy) = (ax - bx, ay - by);
                let d = dx.hypot(dy);
                res.push(d - dist);
                let (gx, gy) = if d > 1e-12 {
                    (dx / d, dy / d)
                } else if dist > 0.0 {
                    (1.0, 0.0)
                } else {
                    (0.0, 0.0)
                };
                jac.pt(r0, a, gx, gy);
                jac.pt(r0, b, -gx, -gy);
            }
            C::PointOnLine { pt, line_a: la, line_b: lb } => {
                let ((px, py), (ax, ay), (bx, by)) = (xy(u, pt)?, xy(u, la)?, xy(u, lb)?);
                let (vx, vy, wx, wy) = (bx - ax, by - ay, px - ax, py - ay);
                let (cross, len) = (vx * wy - vy * wx, vx.hypot(vy));
                if len > 1e-12 {
                    let t = cross / (len * len * len);
                    res.push(cross / len);
                    jac.pt(r0, pt, -vy / len, vx / len);
                    jac.pt(r0, la, (by - py) / len + t * vx, (px - bx) / len + t * vy);
                    jac.pt(r0, lb, wy / len - t * vx, -wx / len - t * vy);
                } else {
                    res.push(cross);
                    jac.pt(r0, pt, -vy, vx);
                    jac.pt(r0, la, by - py, px - bx);
                    jac.pt(r0, lb, wy, -wx);
                }
            }
            C::Parallel { a0, a1, b0, b1 } => {
                let q = (a0, a1, b0, b1);
                let (ux, uy, vx, vy) = seg2(u, q)?;
                let (lu, lv, cross) = (ux.hypot(uy), vx.hypot(vy), ux * vy - uy * vx);
                if lu > 1e-12 && lv > 1e-12 {
                    let s = lu * lv;
                    let cu = cross / (lu * lu * lu * lv);
                    let cv = cross / (lu * lv * lv * lv);
                    res.push(cross / s);
                    jac.pair(
                        r0,
                        q,
                        (vy / s - cu * ux, -vx / s - cu * uy),
                        (-uy / s - cv * vx, ux / s - cv * vy),
                    );
                } else {
                    res.push(cross);
                    jac.pair(r0, q, (vy, -vx), (-uy, ux));
                }
            }
            C::Perpendicular { a0, a1, b0, b1 } => {
                let q = (a0, a1, b0, b1);
                let (ux, uy, vx, vy) = seg2(u, q)?;
                let (lu, lv, dot) = (ux.hypot(uy), vx.hypot(vy), ux * vx + uy * vy);
                if lu > 1e-12 && lv > 1e-12 {
                    let s = lu * lv;
                    let cu = dot / (lu * lu * lu * lv);
                    let cv = dot / (lu * lv * lv * lv);
                    res.push(dot / s);
                    jac.pair(
                        r0,
                        q,
                        (vx / s - cu * ux, vy / s - cu * uy),
                        (ux / s - cv * vx, uy / s - cv * vy),
                    );
                } else {
                    res.push(dot);
                    jac.pair(r0, q, (vx, vy), (ux, uy));
                }
            }
            C::EqualLength { a0, a1, b0, b1 } => {
                let q = (a0, a1, b0, b1);
                let (ux, uy, vx, vy) = seg2(u, q)?;
                let (lu, lv) = (ux.hypot(uy), vx.hypot(vy));
                if lu > 1e-12 && lv > 1e-12 {
                    res.push(lu - lv);
                    jac.pair(r0, q, (ux / lu, uy / lu), (-vx / lv, -vy / lv));
                } else {
                    res.push(ux * ux + uy * uy - (vx * vx + vy * vy));
                    jac.pair(r0, q, (2.0 * ux, 2.0 * uy), (-2.0 * vx, -2.0 * vy));
                }
            }
            C::Midpoint { mid, a, b } => {
                let ((mx, my), (ax, ay), (bx, by)) = (xy(u, mid)?, xy(u, a)?, xy(u, b)?);
                res.push(mx - 0.5 * (ax + bx));
                res.push(my - 0.5 * (ay + by));
                jac.pt(r0, mid, 1.0, 0.0);
                jac.pt(r0, a, -0.5, 0.0);
                jac.pt(r0, b, -0.5, 0.0);
                jac.pt(r1, mid, 0.0, 1.0);
                jac.pt(r1, a, 0.0, -0.5);
                jac.pt(r1, b, 0.0, -0.5);
            }
            C::Concentric { c1, c2 } => {
                let p1 = *lay
                    .ccenters
                    .get(c1.0)
                    .ok_or_else(|| SolveError::Codec(format!("bad circle {}", c1.0)))?;
                let p2 = *lay
                    .ccenters
                    .get(c2.0)
                    .ok_or_else(|| SolveError::Codec(format!("bad circle {}", c2.0)))?;
                let ((x1, y1), (x2, y2)) = (xy(u, p1)?, xy(u, p2)?);
                res.push(x1 - x2);
                res.push(y1 - y2);
                jac.pt(r0, p1, 1.0, 0.0);
                jac.pt(r0, p2, -1.0, 0.0);
                jac.pt(r1, p1, 0.0, 1.0);
                jac.pt(r1, p2, 0.0, -1.0);
            }
            C::CircleRadius { c, r } => {
                let vo = *lay
                    .cvars
                    .get(c.0)
                    .ok_or_else(|| SolveError::Codec(format!("bad circle {}", c.0)))?;
                let cur = match vo {
                    Some(vi) => *u
                        .get(vi)
                        .ok_or_else(|| SolveError::Codec(format!("bad var {vi}")))?,
                    None => *lay
                        .cradii
                        .get(c.0)
                        .ok_or_else(|| SolveError::Codec(format!("bad circle {}", c.0)))?,
                };
                res.push(cur - r);
                if let Some(vi) = vo {
                    jac.add(r0, vi, 1.0);
                }
            }
            C::SymmetricX { a, b, axis_x } => {
                let ((ax, ay), (bx, by)) = (xy(u, a)?, xy(u, b)?);
                res.push(0.5 * (ax + bx) - axis_x);
                res.push(ay - by);
                jac.pt(r0, a, 0.5, 0.0);
                jac.pt(r0, b, 0.5, 0.0);
                jac.pt(r1, a, 0.0, 1.0);
                jac.pt(r1, b, 0.0, -1.0);
            }
            C::SymmetricY { a, b, axis_y } => {
                let ((ax, ay), (bx, by)) = (xy(u, a)?, xy(u, b)?);
                res.push(0.5 * (ay + by) - axis_y);
                res.push(ax - bx);
                jac.pt(r0, a, 0.0, 0.5);
                jac.pt(r0, b, 0.0, 0.5);
                jac.pt(r1, a, 1.0, 0.0);
                jac.pt(r1, b, -1.0, 0.0);
            }
        }
    }
    Ok(res)
}
