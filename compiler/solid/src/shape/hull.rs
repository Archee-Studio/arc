mod cache;

use std::f64::consts::{PI, TAU};
use std::sync::Arc;

use super::Shape;
use super::fast::Analytic;
use crate::outline::{Outline, Ring};
use crate::trace::Past;
use crate::vector::{Box3, RayInv, V3};

const SAG: f64 = 1e-3;
const SLACK: f64 = 1e-6;
const LEAF: usize = 8;
const CLEAN: u8 = 1;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Chord {
    lo: f64,
    hi: f64,
    b2: f64,
    t2: f64,
    x0: f64,
    r0: f64,
    p: f64,
    k: u8,
}

impl Chord {
    fn new(((x0, r0), (x1, r1)): ((f64, f64), (f64, f64))) -> Self {
        let (dx, a0, a1) = (x1 - x0, r0.abs(), r1.abs());
        let rn = if (r0 > 0.0) == (r1 > 0.0) {
            a0.min(a1)
        } else {
            0.0
        };
        let rx = a0.max(a1);
        let (k, p, sp) = if dx.abs() < 1e-12 {
            (1, 0.0, SLACK)
        } else if (r1 - r0).abs() < 1e-12 {
            (0, r0 * r0, SLACK)
        } else {
            let s = (r1 - r0) / dx;
            (2, s, (2.0 * s.abs() + 1.0) * SLACK)
        };
        let (b2, t2) = if rn.is_finite() && rx.is_finite() && sp.is_finite() {
            let (l, h) = ((rn - sp).max(0.0), rx + sp);
            (l * l, h * h)
        } else {
            (0.0, f64::INFINITY)
        };
        Self {
            lo: x0.min(x1) - SLACK,
            hi: x0.max(x1) + SLACK,
            b2,
            t2,
            x0,
            r0,
            p,
            k,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct CNode {
    lo: f64,
    hi: f64,
    b2: f64,
    t2: f64,
    first: usize,
    count: usize,
}

#[derive(Clone, Debug, PartialEq)]
struct ChordTree {
    nodes: Vec<CNode>,
    chords: Vec<Chord>,
}

impl ChordTree {
    fn new(mut ch: Vec<Chord>) -> Self {
        let n = ch.len();
        let mut nodes = Vec::with_capacity(n);
        if n > 0 {
            nodes.push(CNode::default());
            Self::build(&mut ch, 0, n, 0, &mut nodes);
        }
        Self { nodes, chords: ch }
    }

    fn build(ch: &mut [Chord], s: usize, e: usize, id: usize, nodes: &mut Vec<CNode>) {
        let Some(sl) = ch.get_mut(s..e) else { return };
        let (lo, hi, b2, t2) = sl.iter().fold(
            (f64::MAX, f64::MIN, f64::MAX, 0.0_f64),
            |(l, h, b, t), c| (l.min(c.lo), h.max(c.hi), b.min(c.b2), t.max(c.t2)),
        );
        let count = e - s;
        if count <= LEAF {
            if let Some(n) = nodes.get_mut(id) {
                *n = CNode {
                    lo,
                    hi,
                    b2,
                    t2,
                    first: s,
                    count,
                };
            }
            return;
        }
        let h = count / 2;
        sl.select_nth_unstable_by(h, |a, b| (a.lo + a.hi).total_cmp(&(b.lo + b.hi)));
        let first = nodes.len();
        nodes.extend([CNode::default(), CNode::default()]);
        if let Some(n) = nodes.get_mut(id) {
            *n = CNode {
                lo,
                hi,
                b2,
                t2,
                first,
                count: 0,
            };
        }
        Self::build(ch, s, s + h, first, nodes);
        Self::build(ch, s + h, e, first + 1, nodes);
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Reach {
    Length(f64),
    Sweep((f64, f64, f64)),
}

#[inline]
fn in_sweep(y: f64, z: f64, sweep: f64, sin_s: f64, cos_s: f64) -> bool {
    if sweep >= TAU {
        return true;
    }
    if sweep <= 0.0 {
        return false;
    }
    let cr = y.mul_add(sin_s, -(z * cos_s));
    if sweep <= PI {
        ((z > 0.0) & (cr > 0.0)) | ((z.abs() <= 0.0) & (y >= 0.0))
    } else {
        (z >= 0.0) | (cr > 0.0)
    }
}

struct HitBuf([(f64, u8); 64], usize, Vec<(f64, u8)>);
impl HitBuf {
    #[inline]
    fn push(&mut self, t: f64, tag: u8) {
        if self.2.is_empty() {
            if let Some(s) = self.0.get_mut(self.1) {
                *s = (t, tag);
                self.1 += 1;
                return;
            }
            self.2.extend_from_slice(&self.0);
        }
        self.2.push((t, tag));
    }
    #[inline]
    fn slice(&mut self) -> &mut [(f64, u8)] {
        if self.2.is_empty() {
            self.0.get_mut(..self.1).unwrap_or(&mut [])
        } else {
            &mut self.2
        }
    }
}

struct Tq {
    f: V3,
    w: V3,
    sw: (f64, f64, f64),
    a: f64,
    hb: f64,
    c: f64,
    ia: f64,
    ix: f64,
    off: f64,
    tl: f64,
    th: f64,
    xl: f64,
    xh: f64,
    cl: u8,
}

impl Tq {
    #[inline]
    fn emit(&self, b: &mut HitBuf, t: f64, tag: u8) {
        let (sw, ss, cs) = self.sw;
        if sw >= TAU {
            b.push(t, tag);
            return;
        }
        let (y, z) = (t.mul_add(self.w.y, self.f.y), t.mul_add(self.w.z, self.f.z));
        let cr = y.mul_add(ss, -(z * cs));
        let nr =
            (z.abs() <= 1e-4 && y >= -1e-4) || (cr.abs() <= 1e-4 && y.mul_add(cs, z * ss) >= -1e-4);
        if in_sweep(y, z, sw, ss, cs) {
            b.push(t, if nr { 0 } else { tag });
        } else if nr {
            b.push(t, 0);
        }
    }

    #[inline]
    fn ex(&self, b: &mut HitBuf, ch: &Chord, t: f64, ok: u8) {
        let hx = t.mul_add(self.w.x, self.f.x);
        if hx >= ch.lo && hx <= ch.hi {
            self.emit(
                b,
                t,
                if ok != 0 && hx > ch.lo + 1e-4 && hx < ch.hi - 1e-4 {
                    CLEAN
                } else {
                    0
                },
            );
        }
    }

    #[inline]
    fn miss(&self, lo: f64, hi: f64, t2: f64) -> bool {
        t2 < self.off
            || hi < self.xl
            || lo > self.xh
            || (self.w.x.abs() < f64::MIN_POSITIVE && (self.f.x < lo || self.f.x > hi))
    }

    #[inline]
    fn r2(&self, t: f64) -> f64 {
        self.a.mul_add(t, 2.0 * self.hb).mul_add(t, self.c)
    }

    #[inline]
    fn hit(&self, ch: &Chord, b: &mut HitBuf) {
        if self.miss(ch.lo, ch.hi, ch.t2) {
            return;
        }
        if ch.k == 1 {
            if self.w.x.abs() <= 1e-12 {
                return;
            }
            let t = (ch.x0 - self.f.x) * self.ix;
            if t < self.tl || t > self.th {
                return;
            }
            let r2 = self.r2(t);
            if r2 >= ch.b2 && r2 <= ch.t2 {
                let ok = self.cl != 0 && r2 > ch.b2 * 1.001 + 1e-5 && r2 < ch.t2 * 0.999 - 1e-5;
                self.emit(b, t, u8::from(ok));
            }
            return;
        }
        if ch.k == 0 {
            if self.a <= 1e-14 {
                return;
            }
            let d = self.hb.mul_add(self.hb, -(self.a * (self.c - ch.p)));
            if d < 0.0 {
                return;
            }
            let (sq, ok) = (
                d.sqrt(),
                self.cl & u8::from(d > 1e-6 * self.a * ch.p.max(1.0)),
            );
            self.ex(b, ch, (-self.hb - sq) * self.ia, ok);
            self.ex(b, ch, (-self.hb + sq) * self.ia, ok);
            return;
        }
        let base = ch.p.mul_add(self.f.x - ch.x0, ch.r0);
        let rate = ch.p * self.w.x;
        let (aq, hb, cq) = (
            rate.mul_add(-rate, self.a),
            base.mul_add(-rate, self.hb),
            base.mul_add(-base, self.c),
        );
        if aq.abs() < 1e-14 {
            if hb.abs() > 0.5e-14 {
                self.ex(b, ch, -cq / (2.0 * hb), 0);
            }
            return;
        }
        let d = hb.mul_add(hb, -(aq * cq));
        if d < 0.0 {
            return;
        }
        let root = -hb.signum().mul_add(d.sqrt(), hb);
        let ok = self.cl & u8::from(d > 1e-6 * aq.abs() * base.mul_add(base, 1.0));
        self.ex(b, ch, root / aq, ok);
        if root.abs() > 1e-300 {
            self.ex(b, ch, cq / root, ok);
        }
    }
}

#[derive(Debug, PartialEq)]
pub(crate) struct Hull {
    pub(crate) bounds: Box3,
    pub(crate) analytic: Option<Analytic>,
    ring: Ring,
    reach: Reach,
    chords: ChordTree,
    cl: u8,
    pub(crate) past: Past,
}

impl Hull {
    pub(crate) fn cached(shape: &Shape) -> Arc<Self> {
        cache::cached(shape)
    }

    pub(crate) fn new(shape: &Shape) -> Self {
        let outline: &Outline = shape.outline();
        let ring = Ring::new(outline);
        let analytic = Analytic::detect(shape, ring.kind());
        let (reach, chords) = match shape {
            Shape::Extrude { length, .. } => (Reach::Length(*length), ChordTree::new(Vec::new())),
            Shape::Turn { sweep, .. } => {
                let list = if analytic.is_some() {
                    Vec::new()
                } else {
                    outline.chords(SAG).into_iter().map(Chord::new).collect()
                };
                let (sin_s, cos_s) = sweep.sin_cos();
                (Reach::Sweep((*sweep, sin_s, cos_s)), ChordTree::new(list))
            }
        };
        let cl = u8::from(outline.vertices.iter().all(|v| v.bulge.abs() < 1e-9));
        Self {
            bounds: shape.bounds(),
            analytic,
            ring,
            reach,
            chords,
            cl,
            past: Past::default(),
        }
    }

    pub(crate) fn contains(&self, p: V3) -> bool {
        if let Some(a) = self.analytic {
            return a.contains(p);
        }
        match self.reach {
            Reach::Length(len) => p.x > 0.0 && p.x < len && self.ring.contains(p.y, p.z),
            Reach::Sweep((sw, ss, cs)) => {
                in_sweep(p.y, p.z, sw, ss, cs)
                    && self.ring.contains(p.x, p.y.mul_add(p.y, p.z * p.z).sqrt())
            }
        }
    }

    pub(crate) fn contains_batch4(&self, lx: [f64; 4], ly: [f64; 4], lz: [f64; 4]) -> [bool; 4] {
        if let Some(a) = self.analytic {
            return a.contains_batch4(lx, ly, lz);
        }
        match self.reach {
            Reach::Length(len) => {
                let [m0, m1, m2, m3] = lx.map(|x| (x > 0.0) & (x < len));
                if !(m0 | m1 | m2 | m3) {
                    return [false; 4];
                }
                let [h0, h1, h2, h3] = self.ring.contains_batch4(ly, lz);
                [m0 && h0, m1 && h1, m2 && h2, m3 && h3]
            }
            Reach::Sweep((sw, ss, cs)) => {
                let ([y0, y1, y2, y3], [z0, z1, z2, z3]) = (ly, lz);
                let [m0, m1, m2, m3] = if sw >= TAU {
                    [true; 4]
                } else {
                    [
                        in_sweep(y0, z0, sw, ss, cs),
                        in_sweep(y1, z1, sw, ss, cs),
                        in_sweep(y2, z2, sw, ss, cs),
                        in_sweep(y3, z3, sw, ss, cs),
                    ]
                };
                if !(m0 | m1 | m2 | m3) {
                    return [false; 4];
                }
                let r = [
                    y0.mul_add(y0, z0 * z0).sqrt(),
                    y1.mul_add(y1, z1 * z1).sqrt(),
                    y2.mul_add(y2, z2 * z2).sqrt(),
                    y3.mul_add(y3, z3 * z3).sqrt(),
                ];
                let [h0, h1, h2, h3] = self.ring.contains_batch4(lx, r);
                [m0 && h0, m1 && h1, m2 && h2, m3 && h3]
            }
        }
    }

    fn prism(&self, len: f64, f: V3, w: V3, inv: &RayInv, buf: &mut HitBuf) {
        let (tl, th) = if w.x.abs() > 1e-12 {
            let (t0, t1) = (-f.x * inv.inv.x, (len - f.x) * inv.inv.x);
            buf.push(t0, 0);
            buf.push(t1, 0);
            (t0.min(t1) - 1e-9, t0.max(t1) + 1e-9)
        } else if f.x > 0.0 && f.x < len {
            (f64::NEG_INFINITY, f64::INFINITY)
        } else {
            return;
        };
        let (rnd, ir) = (w.y.mul_add(w.y, w.z * w.z), 0.0);
        if rnd.sqrt() * 4.0 * (f.y.abs() + f.z.abs() + self.bounds.size().size() + 1.0) < 1e-14 {
            return;
        }
        let ir = if rnd > 1e-24 { 1.0 / rnd } else { ir };
        for s in self.ring.across((f.y, f.z), (w.y, w.z)) {
            if let Some((c, r)) = s.disc {
                let (y, z) = (f.y - c.0, f.z - c.1);
                let hb = y.mul_add(w.y, z * w.z);
                let d = hb.mul_add(hb, -(rnd * (y.mul_add(y, z * z) - r * r)));
                if d < 0.0 {
                    continue;
                }
                let (sq, cd) = (d.sqrt(), d > 1e-6 * rnd * r * r);
                for t in [(-hb - sq) * ir, (-hb + sq) * ir] {
                    if t >= tl && t <= th && s.holds(t.mul_add(w.y, f.y), t.mul_add(w.z, f.z)) {
                        let hx = t.mul_add(w.x, f.x);
                        buf.push(t, u8::from(cd && hx > 1e-6 && hx < len - 1e-6));
                    }
                }
                continue;
            }
            let ((ey, ez), (dy, dz)) = (
                (s.edge.b.0 - s.edge.a.0, s.edge.b.1 - s.edge.a.1),
                (s.edge.a.0 - f.y, s.edge.a.1 - f.z),
            );
            let ac = w.y.mul_add(ez, -(w.z * ey));
            let aa = ac.abs();
            if aa <= 1e-12 * s.long {
                continue;
            }
            let (u, sl) = (dy.mul_add(w.z, -(dz * w.y)), SLACK * aa.max(1.0));
            if if ac > 0.0 {
                u < -sl || u > ac + sl
            } else {
                u > sl || u < ac - sl
            } {
                continue;
            }
            let t = dy.mul_add(ez, -(dz * ey)) / ac;
            if t >= tl && t <= th && s.holds(t.mul_add(w.y, f.y), t.mul_add(w.z, f.z)) {
                let m = 1e-4 * aa;
                let iu = if ac > 0.0 {
                    u > m && u < ac - m
                } else {
                    u < -m && u > ac + m
                };
                let hx = t.mul_add(w.x, f.x);
                buf.push(
                    t,
                    u8::from(iu && hx > 1e-6 && hx < len - 1e-6 && aa > 1e-6 * s.long),
                );
            }
        }
    }

    fn turned(&self, q: &Tq, buf: &mut HitBuf) {
        let nodes = &self.chords.nodes;
        if !nodes.is_empty() {
            let (mut stk, mut sp, has_wx) = ([0_usize; 64], 1_usize, q.w.x.abs() > 1e-12);
            let ts = if q.a > 1e-12 { -q.hb * q.ia } else { 0.0 };
            while sp > 0 {
                sp -= 1;
                let Some(&nid) = stk.get(sp) else { break };
                let Some(&n) = nodes.get(nid) else { continue };
                if q.miss(n.lo, n.hi, n.t2) {
                    continue;
                }
                if has_wx {
                    let (t0, t1) = ((n.lo - q.f.x) * q.ix, (n.hi - q.f.x) * q.ix);
                    let (ta, tb) = (t0.min(t1).max(q.tl), t0.max(t1).min(q.th));
                    if ta > tb {
                        continue;
                    }
                    let (ra, rb) = (q.r2(ta), q.r2(tb));
                    let rm = if ts >= ta && ts <= tb {
                        q.off
                    } else {
                        ra.min(rb).mul_add(1.0 - 1e-9, -1e-6)
                    };
                    if ra.max(rb) < n.b2 * (1.0 - 1e-6) - 1e-6 || rm > n.t2 {
                        continue;
                    }
                }
                if n.count == 0 {
                    if let Some([s0, s1]) = stk.get_mut(sp..sp + 2) {
                        (*s0, *s1) = (n.first, n.first + 1);
                        sp += 2;
                    }
                    continue;
                }
                if let Some(leaf) = self.chords.chords.get(n.first..n.first + n.count) {
                    for ch in leaf {
                        q.hit(ch, buf);
                    }
                }
            }
        }
        let (sw, ss, cs) = q.sw;
        if sw < TAU {
            if q.w.z.abs() > 1e-12 {
                buf.push(-q.f.z / q.w.z, 0);
            }
            let rate = q.w.z.mul_add(cs, -(q.w.y * ss));
            if rate.abs() > 1e-12 {
                buf.push(-q.f.z.mul_add(cs, -(q.f.y * ss)) / rate, 0);
            }
        }
    }

    pub(crate) fn spans_into(
        &self,
        from: V3,
        way: V3,
        hits: &mut Vec<f64>,
        out: &mut Vec<(f64, f64)>,
    ) {
        self.spans_into_inv(from, way, &RayInv::new(way), hits, out);
    }

    pub(crate) fn spans_into_inv(
        &self,
        f: V3,
        w: V3,
        inv: &RayInv,
        hits: &mut Vec<f64>,
        out: &mut Vec<(f64, f64)>,
    ) {
        hits.clear();
        out.clear();
        let Some(span) = self.bounds.hit_span(f, inv) else {
            return;
        };
        if let Some(a) = self.analytic {
            a.spans_into(f, w, out);
            return;
        }
        let mut buf = HitBuf([(0.0, 0); 64], 0, Vec::new());
        match self.reach {
            Reach::Length(len) => self.prism(len, f, w, inv, &mut buf),
            Reach::Sweep(sw) => {
                let (a, hb, c) = (
                    w.y.mul_add(w.y, w.z * w.z),
                    f.y.mul_add(w.y, f.z * w.z),
                    f.y.mul_add(f.y, f.z * f.z),
                );
                let ia = if a > 1e-12 { 1.0 / a } else { 0.0 };
                let raw = if a > 1e-12 {
                    (hb * hb).mul_add(-ia, c)
                } else {
                    0.0
                };
                let (tl, th) = (span.0 - 1e-6, span.1 + 1e-6);
                let (xl, xh) = if w.x.abs() > 1e-12 {
                    let (x0, x1) = (tl.mul_add(w.x, f.x), th.mul_add(w.x, f.x));
                    (x0.min(x1) - SLACK, x0.max(x1) + SLACK)
                } else {
                    (f.x - SLACK, f.x + SLACK)
                };
                let q = Tq {
                    f,
                    w,
                    sw,
                    a,
                    hb,
                    c,
                    ia,
                    ix: inv.inv.x,
                    off: raw.mul_add(1.0 - 1e-9, c.mul_add(-1e-12, -1e-6)),
                    tl,
                    th,
                    xl,
                    xh,
                    cl: self.cl,
                };
                self.turned(&q, &mut buf);
            }
        }
        let sl = buf.slice();
        let n = sl.len();
        if n < 2 {
            return;
        }
        if let [a, b] = sl {
            if a.0 > b.0 {
                std::mem::swap(a, b);
            }
        } else {
            sl.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        }
        let (mut known, mut inside, mut prev, mut i) = (false, false, f64::NEG_INFINITY, 0);
        while i + 1 < n {
            let (Some(&(a, ta)), Some(&(b, tb))) = (sl.get(i), sl.get(i + 1)) else {
                break;
            };
            let (gap, iso) = (b - a, ta == CLEAN && (i == 0 || a - prev > 1e-6));
            if gap >= 1e-10 {
                let hit = if iso && known && (gap > 1e-6 || tb == CLEAN) {
                    inside = !inside;
                    inside
                } else if iso && i == 0 && a <= span.0 + 1e-5 {
                    (inside, known) = (true, true);
                    true
                } else {
                    inside = self.contains(f + w * f64::midpoint(a, b));
                    known = true;
                    inside
                };
                if hit {
                    match out.last_mut() {
                        Some(last) if a - last.1 < 1e-9 => last.1 = b,
                        _ => out.push((a, b)),
                    }
                }
            } else {
                known = false;
            }
            prev = a;
            i += 1;
        }
    }

    pub(crate) fn spans(&self, from: V3, way: V3) -> Vec<(f64, f64)> {
        let (mut hits, mut out) = (Vec::new(), Vec::new());
        self.spans_into(from, way, &mut hits, &mut out);
        out
    }
}

#[cfg(test)]
#[path = "hull.test.rs"]
mod tests;
