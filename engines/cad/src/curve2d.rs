#![forbid(unsafe_code)]
use std::collections::VecDeque;
use std::f64::consts::{FRAC_PI_2, PI, TAU};
const FAN: U = 8;
const STK: U = 192;
const NIL: U = U::MAX;
type P = [f64; 2];
type B = [f64; 4];
type U = usize;
type F = f64;
const IB: B = [F::INFINITY, F::INFINITY, F::NEG_INFINITY, F::NEG_INFINITY];
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seg2 {
    pub a: P,
    pub b: P,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arc2 {
    pub center: P,
    pub radius: F,
    pub start: F,
    pub sweep: F,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Circle2 {
    pub center: P,
    pub radius: F,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Curve2 {
    Seg(Seg2),
    Arc(Arc2),
    Circle(Circle2),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit2 {
    pub pt: P,
    pub t_a: F,
    pub t_b: F,
    pub residual: F,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum JoinStyle {
    Miter { limit: F },
    Bevel,
    Round { chord_tol: F },
}
#[derive(Clone, Debug, PartialEq)]
pub struct MinedLoops {
    pub outer: Vec<Vec<P>>,
    pub holes: Vec<Vec<P>>,
    pub open_chains: Vec<Vec<P>>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SnapTarget {
    Endpoint,
    Midpoint,
    Center,
    Quadrant,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SnapPoint {
    pub pt: P,
    pub target: SnapTarget,
    pub prim_id: U,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SnapHit {
    pub point: SnapPoint,
    pub dist: F,
}
#[derive(Clone, Copy, Debug)]
struct Nd {
    b: B,
    s: U,
    l: U,
    lv: u8,
}
#[derive(Clone, Debug)]
pub struct SnapRTree2d {
    p: Vec<SnapPoint>,
    n: Vec<Nd>,
    r: Option<U>,
}
#[derive(Clone, Copy)]
enum RK {
    Off,
    Bev(U),
    Rnd,
}
#[derive(Clone, Copy)]
struct RS {
    s: Seg2,
    k: RK,
}
type C = Curve2;
type S = Seg2;
type A = Arc2;
type Ci = Circle2;
type H = Hit2;
type J = JoinStyle;
type SP = SnapPoint;
fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}
fn add(a: P, b: P) -> P {
    [a[0] + b[0], a[1] + b[1]]
}
fn sc(a: P, s: F) -> P {
    [a[0] * s, a[1] * s]
}
fn mid(a: P, b: P) -> P {
    [0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])]
}
fn dot(a: P, b: P) -> F {
    a[0] * b[0] + a[1] * b[1]
}
fn crs(a: P, b: P) -> F {
    a[0] * b[1] - a[1] * b[0]
}
fn dsq(a: P, b: P) -> F {
    let (x, y) = (b[0] - a[0], b[1] - a[1]);
    x * x + y * y
}
fn dst(a: P, b: P) -> F {
    (b[0] - a[0]).hypot(b[1] - a[1])
}
fn nrm(a: F) -> F {
    a.rem_euclid(TAU)
}
fn poc(c: P, r: F, a: F) -> P {
    [c[0] + r * a.cos(), c[1] + r * a.sin()]
}
fn ang(c: P, p: P) -> F {
    (p[1] - c[1]).atan2(p[0] - c[0])
}
fn su(s: &mut [U], i: U, v: U) {
    if let Some(x) = s.get_mut(i) {
        *x = v
    }
}
#[inline]
fn gu(s: &[U], i: U) -> U {
    s.get(i).copied().unwrap_or(0)
}
fn gb(s: &[bool], i: U) -> bool {
    s.get(i).copied().unwrap_or(false)
}
fn gp(s: &[P], i: U) -> P {
    s.get(i).copied().unwrap_or([0.0; 2])
}
fn sb(s: &mut [bool], i: U) {
    if let Some(x) = s.get_mut(i) {
        *x = true
    }
}
fn au(s: &mut [U], i: U) {
    if let Some(x) = s.get_mut(i) {
        *x += 1
    }
}
fn uf(n: U) -> F {
    F::from(u32::try_from(n).unwrap_or(1))
}
fn inb(b: B, p: P) -> bool {
    p[0] >= b[0] && p[0] <= b[2] && p[1] >= b[1] && p[1] <= b[3]
}
fn fc(a: F, b: F) -> core::cmp::Ordering {
    a.total_cmp(&b)
}
fn sl<'a, T>(s: &'a [T], h: &[U], v: U) -> &'a [T] {
    s.get(gu(h, v)..gu(h, v + 1)).unwrap_or(&[])
}
fn ub(a: B, b: B) -> B {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[2].max(b[2]),
        a[3].max(b[3]),
    ]
}
fn pb(b: B, p: P) -> B {
    ub(b, [p[0], p[1], p[0], p[1]])
}
fn f2i(x: F) -> i64 {
    let (b, e) = (x.to_bits(), (x.to_bits() >> 52) & 2047);
    if !x.is_finite() || e < 1023 {
        return 0;
    }
    let s = e - 1023;
    if s >= 62 {
        return if b >> 63 != 0 {
            i64::MIN / 2
        } else {
            i64::MAX / 2
        };
    }
    let m = (b & 0xf_ffff_ffff_ffff) | 1 << 52;
    let v = i64::try_from(if s >= 52 {
        m << (s - 52)
    } else {
        m >> (52 - s)
    })
    .unwrap_or(i64::MAX / 2);
    if b >> 63 != 0 { -v } else { v }
}
impl S {
    pub fn eval(self, t: F) -> P {
        add(self.a, sc(sub(self.b, self.a), t))
    }
}
impl A {
    pub fn eval(self, t: F) -> P {
        poc(self.center, self.radius, self.start + t * self.sweep)
    }
    pub fn param_of_angle(self, a: F, t: F) -> Option<F> {
        let s = self.sweep.abs();
        if s <= 1e-15 || self.radius <= 0.0 {
            return None;
        }
        let (w, d) = (
            (t / self.radius.max(1e-12)).max(1e-14),
            if self.sweep > 0.0 {
                nrm(a - self.start)
            } else {
                nrm(self.start - a)
            },
        );
        if d <= s + w {
            Some((d / s).clamp(0.0, 1.0))
        } else if TAU - d <= w {
            Some(0.0)
        } else {
            None
        }
    }
}
impl Ci {
    pub fn eval(self, t: F) -> P {
        poc(self.center, self.radius, t * TAU)
    }
}
impl C {
    pub fn eval(self, t: F) -> P {
        match self {
            C::Seg(s) => s.eval(t),
            C::Arc(a) => a.eval(t),
            C::Circle(c) => c.eval(t),
        }
    }
}
fn pu(o: &mut Vec<H>, h: H, t: F) {
    let p = (t * 0.5).max(1e-13);
    if h.residual <= t && h.residual.is_finite() && o.iter().all(|e| dsq(e.pt, h.pt) > p * p) {
        o.push(h)
    }
}
fn ct(a: C, b: C, ta: F, tb: F, t: F) -> Option<H> {
    let (ta, tb) = (ta.clamp(0.0, 1.0), tb.clamp(0.0, 1.0));
    let (p, q) = (a.eval(ta), b.eval(tb));
    let r = dst(p, q);
    (r <= t && r.is_finite()).then_some(H {
        pt: mid(p, q),
        t_a: ta,
        t_b: tb,
        residual: r,
    })
}
fn ov(a: S, b: S, t: F) -> Vec<H> {
    let (da, db, mut o, ca, cb) = (sub(a.b, a.a), sub(b.b, b.a), vec![], C::Seg(a), C::Seg(b));
    let (la, lb) = (dot(da, da), dot(db, db));
    if la <= 1e-24 && lb <= 1e-24 {
        return ct(ca, cb, 0.0, 0.0, t).into_iter().collect();
    }
    for q in [0.0, 1.0] {
        if la > 1e-24
            && let Some(h) = ct(ca, cb, dot(sub(b.eval(q), a.a), da) / la, q, t)
        {
            pu(&mut o, h, t)
        }
        if lb > 1e-24
            && let Some(h) = ct(ca, cb, q, dot(sub(a.eval(q), b.a), db) / lb, t)
        {
            pu(&mut o, h, t)
        }
    }
    o
}
pub fn intersect_seg_seg(a: S, b: S, t: F) -> Vec<H> {
    let (t, da, db) = (t.max(0.0), sub(a.b, a.a), sub(b.b, b.a));
    let (la, lb, dn) = (da[0].hypot(da[1]), db[0].hypot(db[1]), crs(da, db));
    if la * lb <= 1e-24 || dn.abs() <= 1e-12 * la * lb {
        return ov(a, b, t);
    }
    let (d, ea, eb) = (sub(b.a, a.a), t / la.max(1e-12), t / lb.max(1e-12));
    let (ta, tb) = (crs(d, db) / dn, crs(d, da) / dn);
    if ta >= -ea && ta <= 1.0 + ea && tb >= -eb && tb <= 1.0 + eb {
        ct(C::Seg(a), C::Seg(b), ta, tb, t).into_iter().collect()
    } else {
        vec![]
    }
}
pub fn intersect_seg_circle(s: S, c: Ci, t: F) -> Vec<H> {
    let (t, mut o, d, cs, cc) = (t.max(0.0), vec![], sub(s.b, s.a), C::Seg(s), C::Circle(c));
    let l2 = dot(d, d);
    let ln = l2.sqrt();
    if c.radius < 0.0 {
        return o;
    }
    if ln <= 1e-15 {
        return ct(cs, cc, 0.0, nrm(ang(c.center, s.a)) / TAU, t)
            .into_iter()
            .collect();
    }
    let t0 = -dot(sub(s.a, c.center), d) / l2;
    let dp = dst(s.eval(t0), c.center);
    if dp > c.radius + t {
        return o;
    }
    let h = if (dp - c.radius).abs() <= t || c.radius <= dp {
        0.0
    } else {
        (c.radius * c.radius - dp * dp).max(0.0).sqrt() / ln
    };
    for &ta in [t0 - h, t0 + h]
        .get(..if h <= 1e-15 { 1 } else { 2 })
        .unwrap_or(&[])
    {
        if ta >= -t / ln && ta <= 1.0 + t / ln {
            let tc = ta.clamp(0.0, 1.0);
            if let Some(x) = ct(cs, cc, tc, nrm(ang(c.center, s.eval(tc))) / TAU, t) {
                pu(&mut o, x, t)
            }
        }
    }
    o
}
pub fn intersect_circle_circle(a: Ci, b: Ci, t: F) -> Vec<H> {
    let (t, mut o, ab) = (t.max(0.0), vec![], sub(b.center, a.center));
    let d = ab[0].hypot(ab[1]);
    if a.radius < 0.0
        || b.radius < 0.0
        || d <= t
        || d > a.radius + b.radius + t
        || d < (a.radius - b.radius).abs() - t
    {
        return o;
    }
    let (u, x) = (
        sc(ab, 1.0 / d),
        (a.radius * a.radius - b.radius * b.radius + d * d) / (2.0 * d),
    );
    let (bs, h2) = (add(a.center, sc(u, x)), a.radius * a.radius - x * x);
    let h = if h2 <= 0.0
        || (d - a.radius - b.radius)
            .abs()
            .min((d - (a.radius - b.radius).abs()).abs())
            <= t
    {
        0.0
    } else {
        h2.sqrt()
    };
    for k in [h, -h].get(..if h <= 1e-15 { 1 } else { 2 }).unwrap_or(&[]) {
        let p = add(bs, [-k * u[1], k * u[0]]);
        if let Some(ht) = ct(
            C::Circle(a),
            C::Circle(b),
            nrm(ang(a.center, p)) / TAU,
            nrm(ang(b.center, p)) / TAU,
            t,
        ) {
            pu(&mut o, ht, t)
        }
    }
    o
}
fn fa(a: C, b: C, hs: Vec<H>, t: F) -> Vec<H> {
    let mut o = vec![];
    for h in hs {
        let (u, v) = (
            match a {
                C::Arc(x) => x.param_of_angle(ang(x.center, h.pt), t),
                _ => Some(h.t_a),
            },
            match b {
                C::Arc(x) => x.param_of_angle(ang(x.center, h.pt), t),
                _ => Some(h.t_b),
            },
        );
        if let (Some(u), Some(v)) = (u, v)
            && let Some(x) = ct(a, b, u, v, t)
        {
            pu(&mut o, x, t)
        }
    }
    o
}
fn ac(a: A) -> Ci {
    Ci {
        center: a.center,
        radius: a.radius,
    }
}
fn g(s: S, a: A, t: F) -> Vec<H> {
    fa(C::Seg(s), C::Arc(a), intersect_seg_circle(s, ac(a), t), t)
}
pub fn intersect_seg_arc(s: S, a: A, t: F) -> Vec<H> {
    g(s, a, t)
}
pub fn intersect_arc_circle(a: A, c: Ci, t: F) -> Vec<H> {
    fa(
        C::Arc(a),
        C::Circle(c),
        intersect_circle_circle(ac(a), c, t),
        t,
    )
}
pub fn intersect_arc_arc(a: A, b: A, t: F) -> Vec<H> {
    fa(
        C::Arc(a),
        C::Arc(b),
        intersect_circle_circle(ac(a), ac(b), t),
        t,
    )
}
fn sw(mut h: Vec<H>) -> Vec<H> {
    for x in &mut h {
        core::mem::swap(&mut x.t_a, &mut x.t_b)
    }
    h
}
pub fn intersect_curves(a: C, b: C, t: F) -> Vec<H> {
    use Curve2::{Arc, Circle, Seg};
    match (a, b) {
        (Seg(x), Seg(y)) => intersect_seg_seg(x, y, t),
        (Seg(x), Arc(y)) => g(x, y, t),
        (Seg(x), Circle(y)) => intersect_seg_circle(x, y, t),
        (Arc(x), Seg(y)) => sw(g(y, x, t)),
        (Arc(x), Arc(y)) => intersect_arc_arc(x, y, t),
        (Arc(x), Circle(y)) => intersect_arc_circle(x, y, t),
        (Circle(x), Seg(y)) => sw(intersect_seg_circle(y, x, t)),
        (Circle(x), Arc(y)) => sw(intersect_arc_circle(y, x, t)),
        (Circle(x), Circle(y)) => intersect_circle_circle(x, y, t),
    }
}
pub fn signed_area(p: &[P]) -> F {
    if p.len() < 3 {
        0.0
    } else {
        0.5 * (0..p.len())
            .map(|i| crs(gp(p, i), gp(p, (i + 1) % p.len())))
            .sum::<F>()
    }
}
fn pip(p: P, pl: &[P]) -> bool {
    let (n, mut z, mut j) = (pl.len(), false, pl.len().saturating_sub(1));
    for i in 0..n {
        let (a, b) = (gp(pl, i), gp(pl, j));
        if (a[1] > p[1]) != (b[1] > p[1])
            && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]
        {
            z = !z
        }
        j = i
    }
    z
}
fn cl(p: &[P], t: F, d: U) -> Vec<P> {
    let (mut c, mut h, t2) = (p.to_vec(), true, t * t);
    if d != 0 {
        let mut o = vec![];
        for &x in p {
            if o.last().is_none_or(|&q: &P| dsq(q, x) > t2) {
                o.push(x)
            }
        }
        while o.len() > 1 && dsq(gp(&o, 0), gp(&o, o.len() - 1)) <= t2 {
            o.pop();
        }
        c = o
    }
    while h && c.len() > 3 {
        h = false;
        let (n, mut nx) = (c.len(), vec![]);
        for i in 0..n {
            let (a, b, e) = (gp(&c, (i + n - 1) % n), gp(&c, i), gp(&c, (i + 1) % n));
            let (u, v) = (sub(b, a), sub(e, b));
            let (lu, lv) = (u[0].hypot(u[1]), v[0].hypot(v[1]));
            if lu > t && lv > t && crs(u, v).abs() <= t * (lu + lv) && dot(u, v) > 0.0 {
                h = true
            } else {
                nx.push(b)
            }
        }
        c = nx
    }
    c
}
fn ast(sw: F, r: F, ct: F) -> U {
    if r <= 1e-12 || ct <= 0.0 {
        return 8;
    }
    let m = (2.0 * (1.0 - ct / r).clamp(-1.0, 1.0).acos()).max(0.05);
    let mut n = 1;
    while n < 256 && uf(n) * m < sw {
        n += 1
    }
    n
}
fn br(pl: &[P], d: F, jn: J, t: F) -> Vec<RS> {
    let (n, ad) = (pl.len(), d.abs());
    let dr: Vec<P> = (0..n)
        .map(|i| {
            let e = sub(gp(pl, (i + 1) % n), gp(pl, i));
            sc(e, 1.0 / e[0].hypot(e[1]).max(1e-15))
        })
        .collect();
    let oa = |k: U| {
        let u = gp(&dr, k);
        add(gp(pl, k), sc([u[1], -u[0]], d))
    };
    let (mut cs, mut ce, mut rw) = (vec![[0.0; 2]; n], vec![[0.0; 2]; n], vec![]);
    for i in 0..n {
        let p0 = (i + n - 1) % n;
        let (t0, t1, pa, pb, v) = (gp(&dr, p0), gp(&dr, i), oa(p0), oa(i), gp(pl, i));
        let (pe, dn) = (add(pa, sub(v, gp(pl, p0))), crs(t0, t1));
        let ht = (dn.abs() > 1e-12).then(|| add(pa, sc(t0, crs(sub(pb, pa), t1) / dn)));
        let mt = match jn {
            J::Miter { limit } => ht.is_some_and(|p| dst(p, v) <= limit * ad + t),
            _ => false,
        };
        if (if d > 0.0 { dn <= 1e-12 } else { dn >= -1e-12 }) || mt {
            let p = ht.unwrap_or(pb);
            if let Some(x) = ce.get_mut(p0) {
                *x = p
            }
            if let Some(x) = cs.get_mut(i) {
                *x = p
            }
            continue;
        }
        if let Some(x) = ce.get_mut(p0) {
            *x = pe
        }
        if let Some(x) = cs.get_mut(i) {
            *x = pb
        }
        if let J::Round { chord_tol } = jn {
            let (a0, a1) = (ang(v, pe), ang(v, pb));
            let sw = if d > 0.0 { nrm(a1 - a0) } else { -nrm(a0 - a1) };
            let st = ast(sw.abs(), ad, chord_tol.max(t));
            let mut pv = pe;
            for k in 1..=st {
                let nx = if k == st {
                    pb
                } else {
                    poc(v, ad, a0 + sw * uf(k) / uf(st))
                };
                rw.push(RS {
                    s: S { a: pv, b: nx },
                    k: RK::Rnd,
                });
                pv = nx
            }
        } else {
            rw.push(RS {
                s: S { a: pe, b: pb },
                k: RK::Bev(i),
            })
        }
    }
    for i in 0..n {
        let (a, b) = (gp(&cs, i), gp(&ce, i));
        if dsq(a, b) > t * t {
            rw.push(RS {
                s: S { a, b },
                k: RK::Off,
            })
        }
    }
    rw
}
fn mc(ss: &[S], t: F) -> Vec<S> {
    let (mut u0, mut o) = (vec![false; ss.len()], vec![]);
    for (i, &a) in ss.iter().enumerate() {
        let d = sub(a.b, a.a);
        let l = d[0].hypot(d[1]);
        if gb(&u0, i) || l <= t {
            continue;
        }
        let (u, mut g) = (sc(d, 1.0 / l), vec![(0.0, l)]);
        sb(&mut u0, i);
        for (j, &b) in ss.iter().enumerate().skip(i + 1) {
            let e = sub(b.b, b.a);
            let m = e[0].hypot(e[1]);
            if gb(&u0, j) || m <= t {
                continue;
            }
            let (v, w) = (sc(e, 1.0 / m), sub(b.a, a.a));
            let (p, q) = (dot(w, u), dot(sub(b.b, a.a), u));
            if crs(u, v).abs() <= 1e-8 && dot(u, v) > 0.0 && crs(w, u).abs() <= t && q > p {
                g.push((p, q));
                sb(&mut u0, j)
            }
        }
        g.sort_unstable_by(|x, y| fc(x.0, y.0));
        let mut em = |l, h| {
            o.push(S {
                a: add(a.a, sc(u, l)),
                b: add(a.a, sc(u, h)),
            })
        };
        let mut it = g.into_iter();
        if let Some((mut lo, mut hi)) = it.next() {
            for (p, q) in it {
                if p <= hi + t {
                    hi = hi.max(q)
                } else {
                    em(lo, hi);
                    lo = p;
                    hi = q
                }
            }
            em(lo, hi)
        }
    }
    o
}
fn st(rw: &[RS], pl: &[P], d: F, jn: J, t: F) -> Vec<S> {
    let mut ps = vec![vec![0.0, 1.0]; rw.len()];
    let bb = |s: S| {
        [
            s.a[0].min(s.b[0]),
            s.a[1].min(s.b[1]),
            s.a[0].max(s.b[0]),
            s.a[1].max(s.b[1]),
        ]
    };
    for (i, &r) in rw.iter().enumerate() {
        let a = bb(r.s);
        for (j, &q) in rw.iter().enumerate().skip(i + 1) {
            let b = bb(q.s);
            if a[2] + t >= b[0] && b[2] + t >= a[0] && a[3] + t >= b[1] && b[3] + t >= a[1] {
                for h in intersect_seg_seg(r.s, q.s, t) {
                    for (k, v) in [(i, h.t_a), (j, h.t_b)] {
                        if let Some(p) = ps.get_mut(k) {
                            p.push(v)
                        }
                    }
                }
            }
        }
    }
    let (ad, ct, n, rs, mut kp) = (
        d.abs(),
        t.max(d.abs() * 1e-6).max(1e-7),
        pl.len(),
        match jn {
            J::Round { chord_tol } => chord_tol.max(0.0),
            _ => 0.0,
        },
        vec![],
    );
    for (i, &r) in rw.iter().enumerate() {
        if let Some(ts) = ps.get_mut(i) {
            ts.sort_unstable_by(|&a, &b| fc(a, b));
            for w in ts.windows(2) {
                let (Some(&x), Some(&y)) = (w.first(), w.get(1)) else {
                    continue;
                };
                let s = S {
                    a: r.s.eval(x),
                    b: r.s.eval(y),
                };
                let m = mid(s.a, s.b);
                let (sa, sb) = match r.k {
                    RK::Bev(c) => ((c + n - 1) % n, c),
                    _ => (NIL, NIL),
                };
                let md = (0..n)
                    .filter(|&k| k != sa && k != sb)
                    .map(|k| {
                        let (a, b) = (gp(pl, k), gp(pl, (k + 1) % n));
                        let v = sub(b, a);
                        let l = dot(v, v);
                        dst(
                            m,
                            if l <= 1e-24 {
                                a
                            } else {
                                add(a, sc(v, (dot(sub(m, a), v) / l).clamp(0.0, 1.0)))
                            },
                        )
                    })
                    .fold(F::INFINITY, F::min);
                if y - x > 1e-9
                    && dsq(s.a, s.b) > t * t
                    && (d > 0.0) != pip(m, pl)
                    && md
                        >= if matches!(r.k, RK::Rnd) {
                            ad - rs - ct
                        } else {
                            ad - ct
                        }
                {
                    kp.push(s)
                }
            }
        }
    }
    mc(&kp, t)
}
pub fn offset_polygon(p: &[P], d: F, j: J, t: F) -> Vec<Vec<P>> {
    let t = t.max(1e-9);
    let c = cl(p, t, 1);
    if c.len() < 3 {
        return vec![];
    }
    if d.abs() <= t {
        return vec![c];
    }
    let (cw, mut w) = (signed_area(&c) < 0.0, c);
    if cw {
        w.reverse()
    }
    let mut o = vec![];
    for r in mine_closed_loops(&st(&br(&w, d, j, t), &w, d, j, t), t * 2.0).outer {
        let mut s = cl(&r, t, 0);
        if s.len() > 2 && signed_area(&s) > t * t {
            if cw {
                s.reverse()
            }
            o.push(s)
        }
    }
    o
}
fn hk(x: i64, y: i64, mk: u64) -> U {
    U::try_from(
        (u64::from_ne_bytes(x.to_ne_bytes()).wrapping_mul(0x9e37_79b9_7f4a_7c15)
            ^ u64::from_ne_bytes(y.to_ne_bytes())
                .wrapping_mul(0xc2b2_ae3d_27d4_eb4f)
                .rotate_left(29))
            & mk,
    )
    .unwrap_or(0)
}
fn gins(es: &mut Vec<(P, i64, i64, U)>, bk: &mut [U], mk: u64, inv: F, t2: F, p: P) -> U {
    let (sx, sy) = (p[0] * inv, p[1] * inv);
    let (fx, fy) = (sx.floor(), sy.floor());
    let (ix, iy) = (f2i(fx), f2i(fy));
    for dx in if sx - fx < 0.5 { [-1, 0] } else { [0, 1] } {
        for dy in if sy - fy < 0.5 { [-1, 0] } else { [0, 1] } {
            let mut c = bk.get(hk(ix + dx, iy + dy, mk)).copied().unwrap_or(NIL);
            while let Some(&(v, x, y, nx)) = es.get(c) {
                if x == ix + dx && y == iy + dy && dsq(v, p) <= t2 {
                    return c;
                }
                c = nx
            }
        }
    }
    let (id, b) = (es.len(), hk(ix, iy, mk));
    es.push((p, ix, iy, bk.get(b).copied().unwrap_or(NIL)));
    su(bk, b, id);
    id
}
fn csr(nv: U, es: &[(U, U)]) -> (Vec<U>, Vec<(U, U)>) {
    let (mut hd, mut i) = (vec![0; nv + 1], 0);
    for &(u, v) in es {
        au(&mut hd, u + 1);
        au(&mut hd, v + 1)
    }
    while i < nv {
        let pv = gu(&hd, i);
        if let Some(x) = hd.get_mut(i + 1) {
            *x += pv
        }
        i += 1
    }
    let (mut cu, mut aj) = (hd.clone(), vec![(0, 0); es.len() * 2]);
    for (ei, &(u, v)) in es.iter().enumerate() {
        for (a, b) in [(u, v), (v, u)] {
            let p = gu(&cu, a);
            if let Some(s) = aj.get_mut(p) {
                *s = (b, ei)
            }
            su(&mut cu, a, p + 1)
        }
    }
    (hd, aj)
}
fn peel(nv: U, es: &[(U, U)], vs: &[P]) -> (Vec<bool>, Vec<Vec<P>>) {
    let (hd, aj) = csr(nv, es);
    let mut dg: Vec<_> = (0..nv).map(|i| gu(&hd, i + 1) - gu(&hd, i)).collect();
    let (mut pl, mut q, mut pd, mut vi, mut ch) = (
        vec![false; es.len()],
        VecDeque::new(),
        vec![0; nv],
        vec![false; es.len()],
        vec![],
    );
    for (v, &d) in dg.iter().enumerate() {
        if d == 1 {
            q.push_back(v)
        }
    }
    while let Some(u) = q.pop_front() {
        for &(w, e) in sl(&aj, &hd, u) {
            if !gb(&pl, e) {
                sb(&mut pl, e);
                if let Some(d) = dg.get_mut(w) {
                    *d = d.saturating_sub(1);
                    if *d == 1 {
                        q.push_back(w)
                    }
                }
            }
        }
    }
    for (e, &(u, v)) in es.iter().enumerate() {
        if gb(&pl, e) {
            au(&mut pd, u);
            au(&mut pd, v)
        }
    }
    for s in 0..nv {
        if gu(&pd, s) == 1 {
            for &(mut x, mut e) in sl(&aj, &hd, s) {
                if gb(&pl, e) && !gb(&vi, e) {
                    let mut c = vec![gp(vs, s)];
                    loop {
                        sb(&mut vi, e);
                        c.push(gp(vs, x));
                        if gu(&pd, x) != 2 {
                            break;
                        }
                        let Some((w, k)) = sl(&aj, &hd, x)
                            .iter()
                            .copied()
                            .find(|&(_, k)| gb(&pl, k) && !gb(&vi, k))
                        else {
                            break;
                        };
                        x = w;
                        e = k
                    }
                    if c.len() > 1 {
                        ch.push(c)
                    }
                }
            }
        }
    }
    (pl, ch)
}
fn trace(nv: U, es: &[(U, U)], vs: &[P]) -> Vec<(Vec<P>, F, B, P)> {
    let ne = es.len();
    if ne == 0 {
        return vec![];
    }
    let (hd, aj) = csr(nv, es);
    let (mut oh, mut tv, mut rk, mut vi, mut fs) = (
        vec![(0.0, 0); ne * 2],
        vec![0; ne * 2],
        vec![0; ne * 2],
        vec![false; ne * 2],
        vec![],
    );
    for (e, &(u, v)) in es.iter().enumerate() {
        su(&mut tv, e * 2, v);
        su(&mut tv, e * 2 + 1, u)
    }
    for v in 0..nv {
        for k in gu(&hd, v)..gu(&hd, v + 1) {
            if let Some(&(w, e)) = aj.get(k) {
                let h = if gu(&tv, e * 2) == w {
                    e * 2
                } else {
                    e * 2 + 1
                };
                if let Some(s) = oh.get_mut(k) {
                    *s = (ang(gp(vs, v), gp(vs, w)), h)
                }
            }
        }
        if let Some(z) = oh.get_mut(gu(&hd, v)..gu(&hd, v + 1)) {
            z.sort_unstable_by(|a, b| fc(a.0, b.0));
            for (r, &(_, h)) in z.iter().enumerate() {
                su(&mut rk, h, r)
            }
        }
    }
    for sh in 0..ne * 2 {
        if gb(&vi, sh) {
            continue;
        }
        let (mut rg, mut h, mut g) = (vec![], sh, 0);
        while !gb(&vi, h) && g <= ne * 2 {
            g += 1;
            sb(&mut vi, h);
            rg.push(gp(vs, gu(&tv, h ^ 1)));
            let v = gu(&tv, h);
            let dv = gu(&hd, v + 1) - gu(&hd, v);
            if dv == 0 {
                break;
            }
            h = oh
                .get(gu(&hd, v) + (gu(&rk, h ^ 1) + dv - 1) % dv)
                .map_or(sh, |&(_, x)| x)
        }
        if rg.len() > 2 {
            let (sa, b) = (signed_area(&rg), rg.iter().fold(IB, |a, &p| pb(a, p)));
            if sa > 1e-12 {
                let c = sc(
                    rg.iter().fold([0.0; 2], |a, &p| add(a, p)),
                    1.0 / uf(rg.len()),
                );
                let q = if pip(c, &rg) {
                    c
                } else {
                    let d = sub(gp(&rg, 1), gp(&rg, 0));
                    let l = d[0].hypot(d[1]).max(1e-12);
                    add(
                        mid(gp(&rg, 0), gp(&rg, 1)),
                        sc([-d[1] / l, d[0] / l], (l * 1e-3).min(1e-5)),
                    )
                };
                fs.push((rg, sa, b, q))
            }
        }
    }
    fs
}
pub fn mine_closed_loops(segs: &[S], tol: F) -> MinedLoops {
    let (t, c) = (tol.max(1e-12), (segs.len().max(4) * 4).next_power_of_two());
    let (mut gs, mut bk, mk, inv, t2, mut es) = (
        Vec::with_capacity(segs.len()),
        vec![NIL; c],
        u64::try_from(c - 1).unwrap_or(0),
        1.0 / (t * 2.001).max(1e-12),
        t * t,
        Vec::with_capacity(segs.len()),
    );
    for &s in segs {
        let (u, v) = (
            gins(&mut gs, &mut bk, mk, inv, t2, s.a),
            gins(&mut gs, &mut bk, mk, inv, t2, s.b),
        );
        if u != v {
            es.push((u.min(v), u.max(v)))
        }
    }
    es.sort_unstable();
    es.dedup();
    let vs: Vec<P> = gs.iter().map(|e| e.0).collect();
    let (nv, mut outer, mut holes) = (vs.len(), vec![], vec![]);
    let (pl, open_chains) = peel(nv, &es, &vs);
    let core: Vec<_> = es
        .iter()
        .enumerate()
        .filter(|&(i, _)| !gb(&pl, i))
        .map(|(_, &e)| e)
        .collect();
    let mut fs = trace(nv, &core, &vs);
    fs.sort_unstable_by(|a, b| fc(b.1, a.1));
    let dp: Vec<_> = (0..fs.len())
        .map(|i| {
            fs.get(i).map_or(0, |&(_, ai, _, p)| {
                (0..i)
                    .filter(|&j| {
                        fs.get(j).is_some_and(|(pr, aj, q, _)| {
                            *aj > ai + 1e-12 && inb(*q, p) && pip(p, pr)
                        })
                    })
                    .count()
            })
        })
        .collect();
    for ((mut r, _, _, _), &d) in fs.into_iter().zip(&dp) {
        if d % 2 == 1 {
            r.reverse();
            holes.push(r)
        } else {
            outer.push(r)
        }
    }
    MinedLoops {
        outer,
        holes,
        open_chains,
    }
}
pub fn mine_closed_curves(cs: &[C], tol: F, ct: F) -> MinedLoops {
    let (mut sg, c) = (vec![], ct.max(tol));
    for &x in cs {
        let (a, mn) = match x {
            C::Seg(s) => {
                sg.push(s);
                continue;
            }
            C::Arc(a) => (a, 1),
            C::Circle(i) => (
                A {
                    center: i.center,
                    radius: i.radius,
                    start: 0.0,
                    sweep: TAU,
                },
                8,
            ),
        };
        let st = ast(a.sweep.abs(), a.radius, c).max(mn);
        let mut p = a.eval(0.0);
        for k in 1..=st {
            let q = if k == st && (a.sweep - TAU).abs() <= 1e-9 {
                a.eval(0.0)
            } else {
                a.eval(uf(k) / uf(st))
            };
            sg.push(S { a: p, b: q });
            p = q
        }
    }
    mine_closed_loops(&sg, tol)
}
fn isq(n: U) -> U {
    if n < 2 {
        return n;
    }
    let (mut l, mut h) = (1, n);
    while l < h {
        let m = l + (h - l) / 2;
        if m <= n / m {
            if m * m == n {
                return m;
            }
            l = m + 1
        } else {
            h = m
        }
    }
    l
}
fn bbd(x: F, y: F, b: B) -> F {
    let (u, v) = (
        (b[0] - x).max(0.0).max(x - b[2]),
        (b[1] - y).max(0.0).max(y - b[3]),
    );
    u * u + v * v
}
fn strs<T>(xs: &mut [T], fx: impl Fn(&T) -> F, fy: impl Fn(&T) -> F) {
    let n = xs.len();
    if n > FAN {
        xs.sort_unstable_by(|a, b| fc(fx(a), fx(b)));
        for c in xs.chunks_mut(isq(n.div_ceil(FAN)) * FAN) {
            c.sort_unstable_by(|a, b| fc(fy(a), fy(b)))
        }
    }
}
fn rt(cs: &[C]) -> Vec<SP> {
    use SnapTarget::{Center, Endpoint, Midpoint, Quadrant};
    let mut o = Vec::with_capacity(cs.len() * 3);
    for (i, &c) in cs.iter().enumerate() {
        let mut e = |pt, target| {
            o.push(SP {
                pt,
                target,
                prim_id: i,
            })
        };
        match c {
            C::Seg(s) => {
                e(s.a, Endpoint);
                e(s.b, Endpoint);
                e(mid(s.a, s.b), Midpoint)
            }
            C::Arc(a) => {
                e(a.eval(0.0), Endpoint);
                e(a.eval(1.0), Endpoint);
                e(a.eval(0.5), Midpoint);
                e(a.center, Center);
                for q in [0.0, FRAC_PI_2, PI, 3.0 * FRAC_PI_2] {
                    if let Some(t) = a.param_of_angle(q, 1e-12)
                        && t > 1e-9
                        && t < 1.0 - 1e-9
                    {
                        e(poc(a.center, a.radius, q), Quadrant)
                    }
                }
            }
            C::Circle(ci) => {
                e(ci.center, Center);
                for q in [0.0, FRAC_PI_2, PI, 3.0 * FRAC_PI_2] {
                    e(poc(ci.center, ci.radius, q), Quadrant)
                }
            }
        }
    }
    o
}
impl SnapRTree2d {
    pub fn from_curves(cs: &[C]) -> Self {
        Self::from_points(rt(cs))
    }
    pub fn from_points(mut p: Vec<SP>) -> Self {
        let k = p.len();
        if k == 0 {
            return Self {
                p,
                n: vec![],
                r: None,
            };
        }
        strs(&mut p, |a| a.pt[0], |a| a.pt[1]);
        let (mut ns, mut ls, mut i) = (Vec::with_capacity(k / 4 + 16), 0, 0);
        while i < k {
            let e = (i + FAN).min(k);
            ns.push(Nd {
                b: p.get(i..e)
                    .unwrap_or(&[])
                    .iter()
                    .fold(IB, |a, q| pb(a, q.pt)),
                s: i,
                l: e - i,
                lv: 0,
            });
            i = e
        }
        let (mut le, mut lv) = (ns.len(), 1u8);
        while le - ls > 1 {
            if let Some(c) = ns.get_mut(ls..le) {
                strs(c, |a| a.b[0] + a.b[2], |a| a.b[1] + a.b[3])
            }
            let (x, mut j) = (le, ls);
            while j < le {
                let e = (j + FAN).min(le);
                ns.push(Nd {
                    b: ns
                        .get(j..e)
                        .unwrap_or(&[])
                        .iter()
                        .fold(IB, |a, d| ub(a, d.b)),
                    s: j,
                    l: e - j,
                    lv,
                });
                j = e
            }
            ls = x;
            le = ns.len();
            lv += 1
        }
        Self {
            p,
            r: ns.len().checked_sub(1),
            n: ns,
        }
    }
    pub fn len(&self) -> U {
        self.p.len()
    }
    pub fn is_empty(&self) -> bool {
        self.p.is_empty()
    }
    pub fn nearest_snap(&self, c: P, md: F) -> Option<SnapHit> {
        let r = self.r?;
        if md < 0.0 {
            return None;
        }
        let (mut bd, mut bt, mut st) = (md * md, None::<SP>, [(0, 0.0); STK]);
        let rd = bbd(c[0], c[1], self.n.get(r)?.b);
        if rd > bd {
            return None;
        }
        let mut q = 1;
        if let Some(s) = st.first_mut() {
            *s = (r, rd)
        }
        while q > 0 {
            q -= 1;
            let Some(&(i, nd)) = st.get(q) else { break };
            if nd > bd {
                continue;
            }
            let Some(no) = self.n.get(i) else { continue };
            if no.lv == 0 {
                for &x in self.p.get(no.s..no.s + no.l).unwrap_or(&[]) {
                    let d = dsq(c, x.pt);
                    if bt.map_or(d <= bd, |b| {
                        d < bd || (d <= bd && (x.prim_id, x.target) < (b.prim_id, b.target))
                    }) {
                        bd = d;
                        bt = Some(x)
                    }
                }
                continue;
            }
            let bs = q;
            for k in no.s..no.s + no.l {
                if let Some(h) = self.n.get(k) {
                    let d = bbd(c[0], c[1], h.b);
                    if d <= bd && q < STK {
                        if let Some(z) = st.get_mut(q) {
                            *z = (k, d)
                        }
                        q += 1
                    }
                }
            }
            for x in bs + 1..q {
                let mut y = x;
                while y > bs
                    && let (Some(&a), Some(&b)) = (st.get(y - 1), st.get(y))
                    && a.1 < b.1
                {
                    st.swap(y - 1, y);
                    y -= 1
                }
            }
        }
        bt.map(|point| SnapHit {
            point,
            dist: bd.sqrt(),
        })
    }
    pub fn query_box(&self, mn: P, mx: P) -> Vec<SP> {
        let (mut o, mut st, mut q) = (vec![], [0; STK], 1);
        let Some(r) = self.r else { return o };
        if let Some(s) = st.first_mut() {
            *s = r
        }
        while q > 0 {
            q -= 1;
            let Some(&i) = st.get(q) else { break };
            let Some(nd) = self.n.get(i) else { continue };
            if nd.b[2] < mn[0] || nd.b[0] > mx[0] || nd.b[3] < mn[1] || nd.b[1] > mx[1] {
                continue;
            }
            if nd.lv == 0 {
                for &x in self.p.get(nd.s..nd.s + nd.l).unwrap_or(&[]) {
                    if inb([mn[0], mn[1], mx[0], mx[1]], x.pt) {
                        o.push(x)
                    }
                }
            } else {
                for k in nd.s..nd.s + nd.l {
                    if q < STK {
                        su(&mut st, q, k);
                        q += 1
                    }
                }
            }
        }
        o
    }
}
#[cfg(test)]
#[path = "curve2d.test.rs"]
mod tests;
