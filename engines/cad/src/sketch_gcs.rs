use std::f64::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct EntityId(pub usize);
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ConstraintId(pub usize);
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pt2 {
    pub x: f64,
    pub y: f64,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Circle2 {
    pub cx: f64,
    pub cy: f64,
    pub r: f64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line2 {
    pub p0: EntityId,
    pub p1: EntityId,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Param2 {
    pub value: f64,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EntityKind {
    Point(Pt2),
    Circle(Circle2),
    Line(Line2),
    Param(Param2),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ConstraintKind {
    Fixed {
        entity: EntityId,
    },
    Coincident {
        a: EntityId,
        b: EntityId,
    },
    Distance {
        a: EntityId,
        b: EntityId,
        value: f64,
    },
    Horizontal {
        line: EntityId,
    },
    Vertical {
        line: EntityId,
    },
    Parallel {
        a: EntityId,
        b: EntityId,
    },
    Perpendicular {
        a: EntityId,
        b: EntityId,
    },
    TangentLineCircle {
        line: EntityId,
        circle: EntityId,
    },
    TangentCircleCircle {
        a: EntityId,
        b: EntityId,
    },
    PointOnLine {
        point: EntityId,
        line: EntityId,
    },
    PointOnCircle {
        point: EntityId,
        circle: EntityId,
    },
    Angle {
        a: EntityId,
        b: EntityId,
        radians: f64,
    },
    EqualLength {
        a: EntityId,
        b: EntityId,
    },
    Symmetric {
        a: EntityId,
        b: EntityId,
        line: EntityId,
    },
    Midpoint {
        point: EntityId,
        line: EntityId,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GcsStatus {
    WellConstrained,
    UnderConstrained { dof: usize },
    OverConstrained { redundant: Vec<ConstraintId> },
    Conflicting { conflict_ids: Vec<ConstraintId> },
}

#[derive(Clone, Debug, PartialEq)]
pub struct IslandReport {
    pub status: GcsStatus,
    pub var_count: usize,
    pub eq_count: usize,
    pub dof: usize,
    pub iterations: usize,
    pub max_residual: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GcsResult {
    pub status: GcsStatus,
    pub islands_solved: usize,
    pub max_residual: f64,
    pub total_iterations: usize,
    pub dof: usize,
    pub redundant: Vec<ConstraintId>,
    pub conflict_ids: Vec<ConstraintId>,
    pub islands: Vec<IslandReport>,
}

type K = ConstraintKind;
type E = EntityKind;
type C = ConstraintId;
type I = EntityId;
#[derive(Clone, Copy, Debug)]
struct Rec {
    id: C,
    k: K,
    t: [f64; 4],
}
#[derive(Clone, Copy)]
struct P {
    x: usize,
    y: usize,
    u: f64,
    v: f64,
}
#[derive(Clone, Copy)]
struct Row {
    e: [(usize, f64); 8],
    n: usize,
    r: f64,
    c: C,
}
impl Row {
    fn s(&self) -> &[(usize, f64)] {
        self.e.get(..self.n).unwrap_or(&[])
    }
}

fn find(p: &mut [usize], mut x: usize) -> usize {
    while let Some(&q) = p.get(x) {
        if q == x {
            return x;
        }
        let g = gi(p, q);
        si(p, x, g);
        x = g
    }
    x
}
fn unite(p: &mut [usize], a: usize, b: usize) {
    let (ra, rb) = (find(p, a), find(p, b));
    if ra != rb {
        si(p, ra.max(rb), ra.min(rb))
    }
}

struct Band {
    n: usize,
    w: usize,
    a: Vec<f64>,
    f: Vec<f64>,
    d: Vec<f64>,
    b: Vec<f64>,
    t: Vec<f64>,
}
impl Band {
    fn new(n: usize, rs: &[Row]) -> Self {
        let bw = rs
            .iter()
            .map(|r| {
                let (l, h) = r
                    .s()
                    .iter()
                    .fold((n, 0), |(l, h), &(c, _)| (l.min(c), h.max(c)));
                h.saturating_sub(l)
            })
            .max()
            .unwrap_or(0);
        let w = bw.min(n.saturating_sub(1)) + 1;
        Self {
            n,
            w,
            a: vec![0.0; n * w],
            f: vec![0.0; n * w],
            d: vec![0.0; n],
            b: vec![0.0; n],
            t: vec![0.0; n],
        }
    }
    fn asm(&mut self, rs: &[Row]) {
        self.a.fill(0.0);
        self.b.fill(0.0);
        for r in rs {
            let s = r.s();
            for (i, &(a, ja)) in s.iter().enumerate() {
                af(&mut self.b, a, -ja * r.r);
                for &(b, jb) in s.get(i..).unwrap_or(&[]) {
                    af(&mut self.a, a.max(b) * self.w + a.abs_diff(b), ja * jb)
                }
            }
        }
    }
    fn fac(&mut self, dm: f64, mp: f64) -> Option<f64> {
        self.f.copy_from_slice(&self.a);
        let (w, mut mn) = (self.w, f64::INFINITY);
        for i in 0..self.n {
            let (bi, st) = (i * w, i.saturating_sub(w - 1));
            let mut di = gf(&self.f, bi)
                + if dm > 0.0 {
                    dm * gf(&self.a, bi).max(1.0)
                } else {
                    0.0
                };
            for j in st..i {
                let mut s = gf(&self.f, bi + i - j);
                for k in st..j {
                    s -= gf(&self.f, bi + i - k) * gf(&self.f, j * w + j - k) * gf(&self.d, k)
                }
                let dj = gf(&self.d, j);
                let l = s / dj;
                sf(&mut self.f, bi + i - j, l);
                di -= l * l * dj;
            }
            if !di.is_finite() || di <= mp {
                return None;
            }
            mn = mn.min(di);
            sf(&mut self.d, i, di);
            sf(&mut self.f, bi, di);
        }
        Some(mn)
    }
    fn step(&mut self, dm: f64, o: &mut [f64]) -> Option<()> {
        self.fac(dm, 1e-18)?;
        let w = self.w;
        for i in 0..self.n {
            let s = gf(&self.b, i)
                - (i.saturating_sub(w - 1)..i)
                    .map(|j| gf(&self.f, i * w + i - j) * gf(&self.t, j))
                    .sum::<f64>();
            sf(&mut self.t, i, s);
        }
        for i in 0..self.n {
            sf(o, i, gf(&self.t, i) / gf(&self.d, i))
        }
        for i in (0..self.n).rev() {
            let xi = gf(o, i);
            for j in i.saturating_sub(w - 1)..i {
                af(o, j, -gf(&self.f, i * w + i - j) * xi)
            }
        }
        Some(())
    }
}

struct Isl {
    es: Vec<I>,
    n: usize,
    pm: Vec<usize>,
    cs: Vec<Rec>,
    ms: Vec<f64>,
}
struct Ev<'a> {
    g: &'a SketchGcs,
    off: &'a [usize],
    pm: &'a [usize],
    x: &'a [f64],
    rs: &'a mut Vec<Row>,
}
impl Ev<'_> {
    fn eo(&self, id: I) -> Option<usize> {
        self.off.get(id.0).copied().filter(|&v| v != usize::MAX)
    }
    fn c(&self, o: usize) -> usize {
        gi(self.pm, o)
    }
    fn v(&self, o: usize) -> f64 {
        gf(self.x, o)
    }
    fn pt(&self, id: I) -> Option<P> {
        let o = self.eo(id)?;
        Some(P {
            x: self.c(o),
            y: self.c(o + 1),
            u: self.v(o),
            v: self.v(o + 1),
        })
    }
    fn ln(&self, id: I) -> Option<(P, P)> {
        let (a, b) = self.g.lids(id)?;
        Some((self.pt(a)?, self.pt(b)?))
    }
    fn pr(&mut self, c: C, r: f64, it: &[(usize, f64)]) {
        let (mut e, mut n) = ([(0, 0.0); 8], 0);
        for &p in it {
            if let Some(s) = e.get_mut(n) {
                *s = p;
                n += 1
            }
        }
        self.rs.push(Row { e, n, r, c });
    }
    fn lp(&mut self, c: C, r: f64, p: (P, P), q: (P, P), u: (f64, f64), v: (f64, f64)) {
        self.pr(
            c,
            r,
            &[
                (p.0.x, -u.0),
                (p.0.y, -u.1),
                (p.1.x, u.0),
                (p.1.y, u.1),
                (q.0.x, -v.0),
                (q.0.y, -v.1),
                (q.1.x, v.0),
                (q.1.y, v.1),
            ],
        );
    }
    fn pl(&mut self, c: C, pt: I, ln: I, sc: f64, off: f64) {
        let (Some(p), Some((a, b))) = (self.pt(pt), self.ln(ln)) else {
            return;
        };
        let (s, d, e) = pld(a, b, p.u, p.v);
        self.pr(
            c,
            sc * s - off,
            &[
                (a.x, -sc * (d.0 + e.0)),
                (a.y, -sc * (d.1 + e.1)),
                (b.x, sc * d.0),
                (b.y, sc * d.1),
                (p.x, sc * e.0),
                (p.y, sc * e.1),
            ],
        );
    }
    fn one(&mut self, r: &Rec, m: f64) {
        use ConstraintKind::*;
        let c = r.id;
        match r.k {
            Fixed { entity: e } => match self.g.ents.get(e.0) {
                Some(E::Line(l)) => {
                    for (pt, k) in [(l.p0, 0), (l.p1, 2)] {
                        if let Some(p) = self.pt(pt) {
                            self.pr(c, p.u - gf(&r.t, k), &[(p.x, 1.0)]);
                            self.pr(c, p.v - gf(&r.t, k + 1), &[(p.y, 1.0)])
                        }
                    }
                }
                Some(k) => {
                    if let Some(o) = self.eo(e) {
                        for i in 0..dof(k) {
                            self.pr(c, self.v(o + i) - gf(&r.t, i), &[(self.c(o + i), 1.0)])
                        }
                    }
                }
                None => {}
            },
            Coincident { a, b } => {
                if let (Some(oa), Some(ob)) = (self.eo(a), self.eo(b)) {
                    let d = if matches!(
                        (self.g.ents.get(a.0), self.g.ents.get(b.0)),
                        (Some(E::Param(_)), _) | (_, Some(E::Param(_)))
                    ) {
                        1
                    } else {
                        2
                    };
                    for i in 0..d {
                        self.pr(
                            c,
                            self.v(oa + i) - self.v(ob + i),
                            &[(self.c(oa + i), 1.0), (self.c(ob + i), -1.0)],
                        )
                    }
                }
            }
            Distance { a, b, value } => {
                if let (Some(p), Some(q)) = (self.pt(a), self.pt(b)) {
                    let (nx, ny, d) = udir(q.u - p.u, q.v - p.v);
                    self.pr(
                        c,
                        d - value,
                        &[(p.x, -nx), (p.y, -ny), (q.x, nx), (q.y, ny)],
                    );
                } else if self.g.lids(b).is_some() {
                    self.pl(c, a, b, m, value)
                } else if self.g.lids(a).is_some() {
                    self.pl(c, b, a, m, value)
                }
            }
            Horizontal { line } | Vertical { line } => {
                if let Some((a, b)) = self.g.lids(line)
                    && let (Some(oa), Some(ob)) = (self.eo(a), self.eo(b))
                {
                    let ax = usize::from(matches!(r.k, Horizontal { .. }));
                    self.pr(
                        c,
                        self.v(ob + ax) - self.v(oa + ax),
                        &[(self.c(oa + ax), -1.0), (self.c(ob + ax), 1.0)],
                    )
                }
            }
            Parallel { a, b } | Perpendicular { a, b } => {
                if let (Some(p), Some(q)) = (self.ln(a), self.ln(b)) {
                    let ((ux, uy, l1, a1), (vx, vy, l2, a2)) = (seg(p.0, p.1), seg(q.0, q.1));
                    let iv = 1.0 / (a1 * a2);
                    let (s, u, v) = if matches!(r.k, Perpendicular { .. }) {
                        let s = (ux * vx + uy * vy) * iv;
                        (
                            s,
                            (vx * iv - s * ux / l1, vy * iv - s * uy / l1),
                            (ux * iv - s * vx / l2, uy * iv - s * vy / l2),
                        )
                    } else {
                        let s = (ux * vy - uy * vx) * iv;
                        (
                            s,
                            (vy * iv - s * ux / l1, -vx * iv - s * uy / l1),
                            (-uy * iv - s * vx / l2, ux * iv - s * vy / l2),
                        )
                    };
                    self.lp(c, s, p, q, u, v)
                }
            }
            TangentLineCircle { .. }
            | TangentCircleCircle { .. }
            | PointOnLine { .. }
            | PointOnCircle { .. }
            | Angle { .. }
            | EqualLength { .. }
            | Symmetric { .. }
            | Midpoint { .. } => self.one_g(r, m),
        }
    }
    fn one_g(&mut self, r: &Rec, m: f64) {
        use ConstraintKind::*;
        let c = r.id;
        match r.k {
            TangentLineCircle { line, circle } => {
                if let Some(oc) = self.eo(circle) {
                    let (b, cc) = (self.rs.len(), self.c(oc + 2));
                    self.pl(c, circle, line, 1.0, m * self.v(oc + 2));
                    if let Some(rw) = self.rs.get_mut(b)
                        && let Some(s) = rw.e.get_mut(rw.n)
                    {
                        *s = (cc, -m);
                        rw.n += 1
                    }
                }
            }
            TangentCircleCircle { a, b } => {
                if let (Some(oa), Some(ob)) = (self.eo(a), self.eo(b)) {
                    let (nx, ny, d) =
                        udir(self.v(ob) - self.v(oa), self.v(ob + 1) - self.v(oa + 1));
                    let (ra, rb) = (self.v(oa + 2), self.v(ob + 2));
                    let (res, da, db) = if m > 0.5 {
                        (d - ra + rb, -1.0, 1.0)
                    } else if m < -0.5 {
                        (d - rb + ra, 1.0, -1.0)
                    } else {
                        (d - ra - rb, -1.0, -1.0)
                    };
                    self.pr(
                        c,
                        res,
                        &[
                            (self.c(oa), -nx),
                            (self.c(oa + 1), -ny),
                            (self.c(oa + 2), da),
                            (self.c(ob), nx),
                            (self.c(ob + 1), ny),
                            (self.c(ob + 2), db),
                        ],
                    )
                }
            }
            PointOnLine { point, line } => self.pl(c, point, line, 1.0, 0.0),
            PointOnCircle { point, circle } => {
                if let (Some(p), Some(oc)) = (self.pt(point), self.eo(circle)) {
                    let (nx, ny, d) = udir(p.u - self.v(oc), p.v - self.v(oc + 1));
                    self.pr(
                        c,
                        d - self.v(oc + 2),
                        &[
                            (p.x, nx),
                            (p.y, ny),
                            (self.c(oc), -nx),
                            (self.c(oc + 1), -ny),
                            (self.c(oc + 2), -1.0),
                        ],
                    )
                }
            }
            Angle { a, b, radians } => {
                if let (Some(p), Some(q)) = (self.ln(a), self.ln(b)) {
                    let ((ux, uy, l1, _), (vx, vy, l2, _)) = (seg(p.0, p.1), seg(q.0, q.1));
                    let mut res = (ux * vy - uy * vx).atan2(ux * vx + uy * vy) - radians;
                    while res > PI {
                        res -= TAU
                    }
                    while res <= -PI {
                        res += TAU
                    }
                    self.lp(c, res, p, q, (uy / l1, -ux / l1), (-vy / l2, vx / l2))
                }
            }
            EqualLength { a, b } => {
                if let (Some(p), Some(q)) = (self.ln(a), self.ln(b)) {
                    let ((ux, uy, lu), (vx, vy, lv)) = (
                        udir(p.1.u - p.0.u, p.1.v - p.0.v),
                        udir(q.1.u - q.0.u, q.1.v - q.0.v),
                    );
                    self.lp(c, lu - lv, p, q, (ux, uy), (-vx, -vy))
                }
            }
            Symmetric { a, b, line } => {
                if let (Some(pa), Some(pb), Some((p0, p1))) =
                    (self.pt(a), self.pt(b), self.ln(line))
                {
                    let (s0, d, e) = pld(p0, p1, 0.5 * (pa.u + pb.u), 0.5 * (pa.v + pb.v));
                    self.pr(
                        c,
                        s0,
                        &[
                            (p0.x, -d.0 - e.0),
                            (p0.y, -d.1 - e.1),
                            (p1.x, d.0),
                            (p1.y, d.1),
                            (pa.x, 0.5 * e.0),
                            (pa.y, 0.5 * e.1),
                            (pb.x, 0.5 * e.0),
                            (pb.y, 0.5 * e.1),
                        ],
                    );
                    let (ux, uy, l2, le) = seg(p0, p1);
                    let (vx, vy) = (pb.u - pa.u, pb.v - pa.v);
                    let s1 = (ux * vx + uy * vy) / le;
                    self.lp(
                        c,
                        s1,
                        (p0, p1),
                        (pa, pb),
                        (vx / le - s1 * ux / l2, vy / le - s1 * uy / l2),
                        (ux / le, uy / le),
                    )
                }
            }
            Midpoint { point, line } => {
                if let (Some(p), Some((a, b))) = (self.pt(point), self.ln(line)) {
                    self.pr(
                        c,
                        p.u - 0.5 * (a.u + b.u),
                        &[(p.x, 1.0), (a.x, -0.5), (b.x, -0.5)],
                    );
                    self.pr(
                        c,
                        p.v - 0.5 * (a.v + b.v),
                        &[(p.y, 1.0), (a.y, -0.5), (b.y, -0.5)],
                    )
                }
            }
            _ => {}
        }
    }
}

#[derive(Clone, Debug)]
pub struct SketchGcs {
    ents: Vec<E>,
    cs: Vec<Rec>,
    max_iters: usize,
    tol: f64,
}
impl Default for SketchGcs {
    fn default() -> Self {
        Self::new()
    }
}
impl SketchGcs {
    #[must_use]
    pub fn new() -> Self {
        Self {
            ents: vec![],
            cs: vec![],
            max_iters: 80,
            tol: 1e-12,
        }
    }
    pub fn set_tolerance(&mut self, tol: f64) {
        if tol.is_finite() && tol > 0.0 {
            self.tol = tol
        }
    }
    pub fn set_max_iterations(&mut self, n: usize) {
        self.max_iters = n.max(1)
    }
    fn pe(&mut self, k: E) -> I {
        let id = EntityId(self.ents.len());
        self.ents.push(k);
        id
    }
    pub fn add_point(&mut self, x: f64, y: f64) -> I {
        self.pe(E::Point(Pt2 { x, y }))
    }
    pub fn add_circle(&mut self, cx: f64, cy: f64, r: f64) -> I {
        self.pe(E::Circle(Circle2 { cx, cy, r }))
    }
    pub fn add_line(&mut self, p0: I, p1: I) -> I {
        self.pe(E::Line(Line2 { p0, p1 }))
    }
    pub fn add_param(&mut self, value: f64) -> I {
        self.pe(E::Param(Param2 { value }))
    }
    #[must_use]
    pub fn point(&self, id: I) -> Option<Pt2> {
        if let Some(&E::Point(p)) = self.ents.get(id.0) {
            Some(p)
        } else {
            None
        }
    }
    #[must_use]
    pub fn circle(&self, id: I) -> Option<Circle2> {
        if let Some(&E::Circle(c)) = self.ents.get(id.0) {
            Some(c)
        } else {
            None
        }
    }
    #[must_use]
    pub fn param(&self, id: I) -> Option<f64> {
        if let Some(&E::Param(p)) = self.ents.get(id.0) {
            Some(p.value)
        } else {
            None
        }
    }
    fn lids(&self, id: I) -> Option<(I, I)> {
        if let Some(&E::Line(l)) = self.ents.get(id.0) {
            Some((l.p0, l.p1))
        } else {
            None
        }
    }
    fn lpts(&self, id: I) -> Option<(Pt2, Pt2)> {
        let (a, b) = self.lids(id)?;
        Some((self.point(a)?, self.point(b)?))
    }

    pub fn add_constraint(&mut self, k: K) -> C {
        let id = ConstraintId(self.cs.len());
        let z = Pt2 { x: 0.0, y: 0.0 };
        let t = match k {
            K::Fixed { entity: e } => match self.ents.get(e.0) {
                Some(&E::Point(p)) => [p.x, p.y, 0.0, 0.0],
                Some(&E::Circle(c)) => [c.cx, c.cy, c.r, 0.0],
                Some(&E::Line(l)) => {
                    let (a, b) = (self.point(l.p0).unwrap_or(z), self.point(l.p1).unwrap_or(z));
                    [a.x, a.y, b.x, b.y]
                }
                Some(&E::Param(p)) => [p.value, 0.0, 0.0, 0.0],
                None => [0.0; 4],
            },
            _ => [0.0; 4],
        };
        self.cs.push(Rec { id, k, t });
        id
    }
    fn cents(&self, kind: K) -> ([I; 9], usize) {
        use ConstraintKind::*;
        let (mut b, mut n) = ([EntityId(0); 9], 0);
        let mut add = |e: I| {
            for id in [
                Some(e),
                self.lids(e).map(|l| l.0),
                self.lids(e).map(|l| l.1),
            ]
            .into_iter()
            .flatten()
            {
                if let Some(s) = b.get_mut(n) {
                    *s = id;
                    n += 1
                }
            }
        };
        match kind {
            Fixed { entity: a } | Horizontal { line: a } | Vertical { line: a } => add(a),
            Symmetric { a, b, line } => {
                add(a);
                add(b);
                add(line)
            }
            Coincident { a, b }
            | Distance { a, b, .. }
            | Parallel { a, b }
            | Perpendicular { a, b }
            | TangentCircleCircle { a, b }
            | Angle { a, b, .. }
            | EqualLength { a, b }
            | TangentLineCircle { line: a, circle: b }
            | PointOnLine { point: a, line: b }
            | Midpoint { point: a, line: b }
            | PointOnCircle {
                point: a,
                circle: b,
            } => {
                add(a);
                add(b)
            }
        }
        (b, n)
    }
    fn islands(&self) -> (Vec<Isl>, Vec<usize>, usize) {
        let ne = self.ents.len();
        let (mut uf, mut sn) = ((0..ne).collect::<Vec<_>>(), vec![0u8; ne]);
        for (i, k) in self.ents.iter().enumerate() {
            if let E::Line(l) = k {
                unite(&mut uf, i, l.p0.0);
                unite(&mut uf, i, l.p1.0)
            }
        }
        let cf: Vec<_> = self
            .cs
            .iter()
            .map(|r| {
                let (es, en) = self.cents(r.k);
                let f = es.first().copied().filter(|_| en > 0);
                if let Some(fid) = f {
                    for &e in es.get(..en).unwrap_or(&[]) {
                        if let Some(t) = sn.get_mut(e.0) {
                            *t = 1
                        }
                        unite(&mut uf, fid.0, e.0)
                    }
                }
                f
            })
            .collect();
        let (mut free, mut grp, mut cg, mut off) =
            (0, vec![vec![]; ne], vec![vec![]; ne], vec![usize::MAX; ne]);
        for (i, k) in self.ents.iter().enumerate() {
            if sn.get(i).copied().unwrap_or(0) == 0 {
                free += dof(k)
            } else if let Some(g) = grp.get_mut(find(&mut uf, i)) {
                g.push(EntityId(i))
            }
        }
        for (&r, f) in self.cs.iter().zip(cf) {
            if let Some(fid) = f
                && let Some(g) = cg.get_mut(find(&mut uf, fid.0))
            {
                g.push(r)
            }
        }
        let mut out = vec![];
        for (es, cs) in grp.into_iter().zip(cg) {
            let (mut n, mut act) = (0, vec![]);
            for e in es {
                let d = self.ents.get(e.0).map_or(0, dof);
                if d > 0 {
                    si(&mut off, e.0, n);
                    n += d;
                    act.push(e)
                }
            }
            if cs.is_empty() {
                free += n;
                continue;
            }
            let ms = cs.iter().map(|r| self.mode(r.k)).collect();
            out.push(Isl {
                es: act,
                n,
                pm: (0..n).collect(),
                cs,
                ms,
            });
        }
        (out, off, free)
    }
    fn mode(&self, k: K) -> f64 {
        match k {
            K::TangentLineCircle { line, circle } => {
                if let (Some((a, b)), Some(c)) = (self.lpts(line), self.circle(circle))
                    && sdist(a, b, Pt2 { x: c.cx, y: c.cy }) < 0.0
                {
                    -1.0
                } else {
                    1.0
                }
            }
            K::TangentCircleCircle { a, b } => {
                if let (Some(ca), Some(cb)) = (self.circle(a), self.circle(b)) {
                    let d = (cb.cx - ca.cx).hypot(cb.cy - ca.cy);
                    if (d - ca.r - cb.r).abs() <= (d - (ca.r - cb.r).abs()).abs() {
                        0.0
                    } else if ca.r >= cb.r {
                        1.0
                    } else {
                        -1.0
                    }
                } else {
                    0.0
                }
            }
            K::Distance { a, b, .. } => {
                if let Some((p, (p0, p1))) = self
                    .point(a)
                    .zip(self.lpts(b))
                    .or_else(|| self.point(b).zip(self.lpts(a)))
                    && sdist(p0, p1, p) < 0.0
                {
                    -1.0
                } else {
                    1.0
                }
            }
            _ => 1.0,
        }
    }
    fn eval(&self, isl: &Isl, off: &[usize], x: &[f64], rs: &mut Vec<Row>) {
        rs.clear();
        let mut ev = Ev {
            g: self,
            off,
            pm: &isl.pm,
            x,
            rs,
        };
        for (r, &m) in isl.cs.iter().zip(&isl.ms) {
            ev.one(r, m)
        }
    }
    fn solve_isl(&mut self, isl: &mut Isl, off: &[usize]) -> IslandReport {
        let n = isl.n;
        let (mut x, mut xt, mut dx, mut rs, mut tr) =
            (vec![0.0; n], vec![0.0; n], vec![0.0; n], vec![], vec![]);
        for &e in &isl.es {
            let o = gi(off, e.0);
            match self.ents.get(e.0) {
                Some(&E::Point(p)) => {
                    sf(&mut x, o, p.x);
                    sf(&mut x, o + 1, p.y)
                }
                Some(&E::Circle(c)) => {
                    sf(&mut x, o, c.cx);
                    sf(&mut x, o + 1, c.cy);
                    sf(&mut x, o + 2, c.r)
                }
                Some(&E::Param(p)) => sf(&mut x, o, p.value),
                _ => {}
            }
        }
        self.eval(isl, off, &x, &mut rs);
        if n > 24 {
            isl.pm = rcm(n, &rs);
            self.eval(isl, off, &x, &mut rs)
        }
        let (mut bd, mut lm, mut it, mut cs, mut mr) =
            (Band::new(n, &rs), 1e-3, 0, hsq(&rs), mres(&rs));
        while it < self.max_iters && mr > self.tol {
            it += 1;
            bd.asm(&rs);
            let mut ok = 0u8;
            for _ in 0..16 {
                if bd.step(lm, &mut dx).is_some() {
                    for i in 0..n {
                        sf(&mut xt, i, gf(&x, i) + gf(&dx, gi(&isl.pm, i)))
                    }
                    self.eval(isl, off, &xt, &mut tr);
                    let (nc, nm) = (hsq(&tr), mres(&tr));
                    if nc.is_finite() && (nc < cs || nm < mr) {
                        x.copy_from_slice(&xt);
                        std::mem::swap(&mut rs, &mut tr);
                        cs = nc;
                        mr = nm;
                        lm = (lm * 0.2).max(1e-14);
                        ok = 1;
                        break;
                    }
                }
                lm = (lm * 10.0).max(1e-10);
                if lm > 1e12 {
                    break;
                }
            }
            if ok == 0 {
                break;
            }
        }
        for &e in &isl.es {
            let o = gi(off, e.0);
            match self.ents.get_mut(e.0) {
                Some(E::Point(p)) => {
                    p.x = gf(&x, o);
                    p.y = gf(&x, o + 1)
                }
                Some(E::Circle(c)) => {
                    c.cx = gf(&x, o);
                    c.cy = gf(&x, o + 1);
                    c.r = gf(&x, o + 2).max(1e-9)
                }
                Some(E::Param(p)) => p.value = gf(&x, o),
                _ => {}
            }
        }
        diagnose(&mut bd, n, &rs, mr, it, self.tol)
    }
    pub fn solve(&mut self) -> GcsResult {
        let (mut isls, off, mut dof) = self.islands();
        let (mut reps, mut mr, mut it, mut rd, mut cf) =
            (Vec::with_capacity(isls.len()), 0.0f64, 0, vec![], vec![]);
        for isl in &mut isls {
            let r = self.solve_isl(isl, &off);
            mr = mr.max(r.max_residual);
            it += r.iterations;
            dof += r.dof;
            match &r.status {
                GcsStatus::OverConstrained { redundant } => rd.extend(redundant),
                GcsStatus::Conflicting { conflict_ids } => cf.extend(conflict_ids),
                _ => {}
            }
            reps.push(r);
        }
        rd.sort();
        rd.dedup();
        cf.sort();
        cf.dedup();
        GcsResult {
            status: st_of(dof, &rd, &cf),
            islands_solved: reps.len(),
            max_residual: mr,
            total_iterations: it,
            dof,
            redundant: rd,
            conflict_ids: cf,
            islands: reps,
        }
    }
}

fn vn(v: &[f64]) -> f64 {
    v.iter().map(|&x| x * x).sum::<f64>().sqrt()
}
fn diagnose(bd: &mut Band, n: usize, rs: &[Row], mr: f64, it: usize, tol: f64) -> IslandReport {
    let (m, ct) = (rs.len(), (tol * 100.0).max(1e-7));
    if m == n && mr <= ct {
        bd.asm(rs);
        let md = (0..n).map(|i| gf(&bd.a, i * bd.w)).fold(1.0f64, f64::max);
        if let Some(mp) = bd.fac(0.0, 1e-12)
            && mp > 1e-10 * md
        {
            return IslandReport {
                status: GcsStatus::WellConstrained,
                var_count: n,
                eq_count: m,
                dof: 0,
                iterations: it,
                max_residual: mr,
            };
        }
    }
    let mut b: Vec<Vec<f64>> = vec![];
    let (mut bc, mut rd, mut cf, mut w) = (vec![], vec![], vec![], vec![0.0; n]);
    for rw in rs {
        w.fill(0.0);
        for &(c, v) in rw.s() {
            af(&mut w, c, v)
        }
        let n0 = vn(&w);
        if n0 <= 1e-12 {
            if rw.r.abs() > ct {
                cf.push(rw.c)
            } else {
                rd.push(rw.c)
            }
            continue;
        }
        let mut co = vec![0.0; b.len()];
        for _ in 0..2 {
            for (bi, q) in b.iter().enumerate() {
                let d: f64 = w.iter().zip(q).map(|(&x, &y)| x * y).sum();
                af(&mut co, bi, d);
                for (wi, &qi) in w.iter_mut().zip(q) {
                    *wi -= d * qi
                }
            }
        }
        let rem = vn(&w);
        if rem > 1e-8 * n0 {
            b.push(w.iter().map(|&x| x / rem).collect());
            bc.push(rw.c)
        } else if rw.r.abs() > ct {
            cf.push(rw.c);
            for (&c, &id) in co.iter().zip(&bc) {
                if c.abs() > 1e-6 {
                    cf.push(id)
                }
            }
        } else {
            rd.push(rw.c)
        }
    }
    if mr > ct {
        for rw in rs {
            if rw.r.abs() > ct {
                cf.push(rw.c)
            }
        }
    }
    rd.sort();
    rd.dedup();
    cf.sort();
    cf.dedup();
    let dof = n.saturating_sub(b.len());
    IslandReport {
        status: st_of(dof, &rd, &cf),
        var_count: n,
        eq_count: m,
        dof,
        iterations: it,
        max_residual: mr,
    }
}

fn rcm(n: usize, rs: &[Row]) -> Vec<usize> {
    let mut adj: Vec<Vec<usize>> = vec![vec![]; n];
    for rw in rs {
        for (i, &(a, _)) in rw.s().iter().enumerate() {
            for &(b, _) in rw.s().get(i + 1..).unwrap_or(&[]) {
                if a != b {
                    if let Some(l) = adj.get_mut(a) {
                        l.push(b)
                    }
                    if let Some(l) = adj.get_mut(b) {
                        l.push(a)
                    }
                }
            }
        }
    }
    let mut vis = vec![0usize; n];
    let mut q = Vec::with_capacity(n);
    for s in 0..n {
        if gi(&vis, s) != 0 {
            continue;
        }
        let sd = (s..n)
            .filter(|&i| gi(&vis, i) == 0)
            .min_by_key(|&i| adj.get(i).map_or(0, Vec::len))
            .unwrap_or(s);
        si(&mut vis, sd, 1);
        let mut h = q.len();
        q.push(sd);
        while let Some(&u) = q.get(h) {
            h += 1;
            for &w in adj.get(u).map(Vec::as_slice).unwrap_or(&[]) {
                if let Some(v) = vis.get_mut(w)
                    && *v == 0
                {
                    *v = 1;
                    q.push(w)
                }
            }
        }
    }
    q.reverse();
    let mut pm = vec![0; n];
    for (p, &o) in q.iter().enumerate() {
        si(&mut pm, o, p)
    }
    pm
}

fn st_of(dof: usize, rd: &[C], cf: &[C]) -> GcsStatus {
    use GcsStatus::*;
    if !cf.is_empty() {
        Conflicting {
            conflict_ids: cf.to_vec(),
        }
    } else if !rd.is_empty() {
        OverConstrained {
            redundant: rd.to_vec(),
        }
    } else if dof > 0 {
        UnderConstrained { dof }
    } else {
        WellConstrained
    }
}
fn dof(k: &E) -> usize {
    match k {
        E::Point(_) => 2,
        E::Circle(_) => 3,
        E::Line(_) => 0,
        E::Param(_) => 1,
    }
}
fn seg(a: P, b: P) -> (f64, f64, f64, f64) {
    let (dx, dy) = (b.u - a.u, b.v - a.v);
    let l2 = (dx * dx + dy * dy).max(1e-24);
    (dx, dy, l2, l2.sqrt())
}
fn pld(a: P, b: P, px: f64, py: f64) -> (f64, (f64, f64), (f64, f64)) {
    let (ux, uy, l2, le) = seg(a, b);
    let (wx, wy) = (px - a.u, py - a.v);
    let s = (ux * wy - uy * wx) / le;
    (
        s,
        (wy / le - s * ux / l2, -wx / le - s * uy / l2),
        (-uy / le, ux / le),
    )
}
fn udir(dx: f64, dy: f64) -> (f64, f64, f64) {
    let d = dx.hypot(dy);
    if d > 1e-12 {
        (dx / d, dy / d, d)
    } else {
        (1.0, 0.0, d)
    }
}
fn sdist(a: Pt2, b: Pt2, p: Pt2) -> f64 {
    let (ux, uy) = (b.x - a.x, b.y - a.y);
    (ux * (p.y - a.y) - uy * (p.x - a.x)) / ux.hypot(uy).max(1e-12)
}
fn hsq(r: &[Row]) -> f64 {
    0.5 * r.iter().map(|w| w.r * w.r).sum::<f64>()
}
fn mres(r: &[Row]) -> f64 {
    r.iter().map(|w| w.r.abs()).fold(0.0f64, f64::max)
}
#[inline]
fn gf(s: &[f64], i: usize) -> f64 {
    s.get(i).copied().unwrap_or(0.0)
}
#[inline]
fn gi(s: &[usize], i: usize) -> usize {
    s.get(i).copied().unwrap_or(0)
}
#[inline]
fn si(s: &mut [usize], i: usize, v: usize) {
    if let Some(x) = s.get_mut(i) {
        *x = v
    }
}
#[inline]
fn sf(s: &mut [f64], i: usize, v: f64) {
    if let Some(x) = s.get_mut(i) {
        *x = v
    }
}
#[inline]
fn af(s: &mut [f64], i: usize, v: f64) {
    if let Some(x) = s.get_mut(i) {
        *x += v
    }
}

#[cfg(test)]
#[path = "sketch_gcs.test.rs"]
mod tests;
