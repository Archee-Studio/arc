mod held;

use std::collections::{BTreeMap, VecDeque};
use std::f64::consts::{PI, TAU};

use arc_kernel::solid::{Body, V3};

use crate::error::MachineError;
use crate::gear::{Form, Gear, gears};
use crate::model::Design;
use crate::roll::{element, named};
use crate::value::Value;
use held::Held;

const TAN_AN: f64 = 0.363_970_234_266_202_4;
const SWEEP: u32 = 36;
const SLICES: u32 = 5;
const TOL_K: f64 = 0.04;
const RTOL: f64 = 1e-4;

#[derive(Clone, Debug, PartialEq)]
pub struct Pair { pub a: String, pub b: String, pub teeth: (f64, f64), pub ratio: f64 }

#[derive(Clone, Debug, PartialEq)]
pub struct Spin {
    pub parts: Vec<String>,
    pub at: V3,
    pub axis: V3,
    pub speed: Option<f64>,
    pub axial: f64,
    pub reactions: [V3; 2],
    pub force_error: f64,
    pub moment_error: f64,
}

impl Spin {
    #[must_use]
    pub fn load_at(&self, t_nm: f64) -> ([V3; 2], f64) {
        let [a, b] = self.reactions;
        ([a * t_nm, b * t_nm], self.axial * t_nm)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Roll { pub path: String, pub count: f64, pub cage: f64, pub spin: f64 }

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Motion {
    pub turning: Vec<Spin>,
    pub standing: Vec<String>,
    pub pairs: Vec<Pair>,
    pub rolls: Vec<Roll>,
    pub unsaid: Vec<String>,
    pub faults: Vec<String>,
    pub swept_checks: usize,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Mesh { pub a: usize, pub b: usize, pub ratio: f64, pub fits: bool, at: V3, out: [V3; 2] }

struct Touch { out: [V3; 2], at: V3 }

fn across(a: V3, b: V3, ax: V3) -> V3 { let g = b - a; g - ax * g.dot(ax) }
fn near(a: f64, b: f64, m: f64) -> bool { (a - b).abs() < m }
fn span_on(g: &Gear, ax: V3) -> (f64, f64) {
    let (p0, p1) = (g.pose.apply(V3::X * g.low).dot(ax), g.pose.apply(V3::X * g.high).dot(ax));
    (p0.min(p1), p0.max(p1))
}

fn parallel(a: &Gear, b: &Gear) -> Option<Touch> {
    if !near(a.axis().dot(b.axis()).abs(), 1.0, 1e-6) { return None; }
    let (gap, along) = (across(a.middle(), b.middle(), a.axis()), (b.middle() - a.middle()).dot(a.axis()));
    (near(gap.size(), a.pitch + b.pitch, 0.6 * a.module) && along.abs() < 0.9 * f64::midpoint(a.high - a.low, b.high - b.low))
        .then(|| Touch { out: [gap.unit(), -gap.unit()], at: a.middle() + a.axis() * (along / 2.0) })
}

fn conical(a: &Gear, b: &Gear) -> Option<Touch> {
    let cone = |g: &Gear| match g.form {
        Form::Bevel { apex, reach, cone, .. } => Some((g.pose.apply(V3::X * apex), g.axis() * reach.signum(), cone)),
        _ => None,
    };
    let ((t1, w1, c1), (t2, w2, c2)) = (cone(a)?, cone(b)?);
    if (t1 - t2).size() > a.module || !near(w1.dot(w2).clamp(-1.0, 1.0).acos(), c1 + c2, 0.01) { return None; }
    Some(Touch { out: [across(V3::default(), w2, w1).unit(), across(V3::default(), w1, w2).unit()], at: t1 })
}

fn crossed(a: &Gear, b: &Gear) -> Option<Touch> {
    let (Form::Worm { .. }, Form::Wheel { .. }) = (&a.form, &b.form) else { return None; };
    let gap = across(a.middle(), b.middle(), a.axis());
    (near(a.axis().dot(b.axis()), 0.0, 1e-6) && gap.unit().dot(b.axis()).abs() < 0.01 && near(gap.size(), a.pitch + b.pitch, 0.6 * a.module))
        .then(|| Touch { out: [gap.unit(), -gap.unit()], at: b.middle() })
}

impl Gear {
    fn beside(&self, out: V3) -> V3 { match self.form { Form::Worm { .. } => self.axis(), _ => self.axis().cross(out) } }
    fn passed(&self, out: V3, at: V3) -> f64 {
        let w = self.pose.unturn(out);
        let (a, x) = (w.z.atan2(w.y) - self.turn, self.pose.undo(at).x);
        match self.form {
            Form::Straight { rate, .. } => (a - rate * x) * self.teeth / TAU,
            Form::Worm { along, .. } => (x - along * a) / (PI * self.module),
            Form::Bevel { .. } | Form::Wheel { .. } => a * self.teeth / TAU,
        }
    }
    fn shift(&mut self, p: f64) {
        self.turn += match self.form { Form::Worm { along, .. } => p * PI * self.module / along, _ => -p * TAU / self.teeth };
    }
}

pub(crate) fn meshed(gears: &mut [Gear]) -> Vec<Mesh> {
    let (mut out, mut set) = (Vec::new(), vec![false; gears.len()]);
    for i in 0..gears.len() {
        for j in 0..gears.len() {
            let (Some(a), Some(b)) = (gears.get(i), gears.get(j)) else { continue };
            if a.body == b.body || !near(a.module, b.module, 0.01 * a.module) { continue; }
            let touch = match (&a.form, &b.form) {
                (Form::Straight { .. }, Form::Straight { .. }) if i < j => parallel(a, b),
                (Form::Bevel { .. }, Form::Bevel { .. }) if i < j => conical(a, b),
                _ => crossed(a, b),
            };
            let Some(Touch { out: [o1, o2], at }) = touch else { continue };
            let sense = a.beside(o1).dot(b.beside(o2)).signum();
            let ratio = match a.form { Form::Worm { along, .. } => -sense * along / b.pitch, _ => sense * a.teeth / b.teeth };
            let fits = match (&a.form, &b.form) {
                (Form::Straight { rate: r1, .. }, Form::Straight { rate: r2, .. }) => near(r1 * a.pitch, r2 * b.pitch * sense * a.axis().dot(b.axis()).signum(), 0.01),
                _ => true,
            };
            let (h, t) = (a.passed(o1, at), b.passed(o2, at));
            let (k, by) = if set.get(j) == Some(&true) { (i, sense.mul_add(t + 0.5, -h)) } else { (j, sense.mul_add(h + 0.5, -t)) };
            if let Some(g) = gears.get_mut(k) { g.shift(by); }
            for x in [i, j] { if let Some(d) = set.get_mut(x) { *d = true; } }
            out.push(Mesh { a: i, b: j, ratio, fits, at, out: [o1, o2] });
        }
    }
    out
}

fn hw_at(fl: &[(f64, f64)], r: f64) -> Option<f64> {
    let (f, l) = (fl.first()?, fl.last()?);
    if r < f.0 - 1e-9 || r > l.0 + 1e-9 { return None; }
    Some(match fl.iter().zip(fl.iter().skip(1)).find(|(_, b)| r <= b.0) {
        Some((a, b)) if b.0 > a.0 => (b.1 - a.1).mul_add(((r - a.0) / (b.0 - a.0)).clamp(0.0, 1.0), a.1),
        Some((a, _)) => a.1,
        None => l.1,
    })
}

fn tooth_hit(s: &Gear, d: &Gear, os: V3, xs: f64, ds: f64, dd: f64, dist: f64) -> f64 {
    let (Form::Straight { flank: sf, rate: sr }, Form::Straight { flank: df, rate: dr }) = (&s.form, &d.form) else { return 0.0; };
    let (Some(dr0), Some(dt)) = (df.first().map(|p| p.0), df.last().map(|p| p.0)) else { return 0.0; };
    let (ps, pd, lo) = (TAU / s.teeth, TAU / d.teeth, s.pose.unturn(os));
    let (phi, bs) = (lo.z.atan2(lo.y), s.turn + ds + sr * xs);
    let win = (dist.mul_add(dist, s.tip * s.tip - dt * dt) / (2.0 * dist * s.tip).max(1e-9)).clamp(-1.0, 1.0).acos() + ps;
    let (k0, span) = (((phi - bs) / ps).round(), (win / ps).ceil().max(1.0));
    let (mut worst, mut off) = (0.0_f64, -span);
    while off <= span {
        let mid = (k0 + off).mul_add(ps, bs);
        if ((mid - phi + PI).rem_euclid(TAU) - PI).abs() <= win {
            for (r, hw) in sf {
                for sgn in [-1.0_f64, 1.0] {
                    let ang = sgn.mul_add(*hw, mid);
                    let loc = d.pose.undo(s.pose.apply(V3::new(xs, r * ang.cos(), r * ang.sin())));
                    let rd = loc.y.hypot(loc.z);
                    if rd > dt { continue; }
                    let pen = if rd < dr0 { dr0 - rd } else if let Some(h) = hw_at(df, rd) {
                        let rem = (loc.z.atan2(loc.y) - (d.turn + dd + dr * loc.x)).rem_euclid(pd);
                        (h - rem.min(pd - rem)).max(0.0) * rd
                    } else { 0.0 };
                    worst = worst.max(pen);
                }
            }
        }
        off += 1.0;
    }
    worst
}

fn swept_pen(a: &Gear, b: &Gear, m: &Mesh) -> f64 {
    match (&a.form, &b.form) {
        (Form::Straight { rate: r1, .. }, Form::Straight { rate: r2, .. }) => {
            let ax = a.axis();
            let ((a0, a1), (b0, b1)) = (span_on(a, ax), span_on(b, ax));
            let (v0, v1) = (a0.max(b0), a1.min(b1));
            if v1 <= v0 { return 0.0; }
            let ([oa, ob], d, ar, pa) = (m.out, across(a.middle(), b.middle(), ax).size(), a.middle(), TAU / a.teeth);
            let sl = if r1.abs() > 1e-9 || r2.abs() > 1e-9 { SLICES } else { 1 };
            let mut w = 0.0_f64;
            for k in 1..=sl {
                let p = ar + ax * ((v1 - v0).mul_add(f64::from(k) / f64::from(sl + 1), v0) - ar.dot(ax));
                let (xa, xb) = (a.pose.undo(p).x, b.pose.undo(p).x);
                for st in 0..SWEEP {
                    let da = pa * f64::from(st) / f64::from(SWEEP);
                    let db = da * m.ratio;
                    w = w.max(tooth_hit(a, b, oa, xa, da, db, d)).max(tooth_hit(b, a, ob, xb, db, da, d));
                }
            }
            w
        }
        (Form::Worm { root, .. }, Form::Wheel { flank, .. }) => {
            let g = across(a.middle(), b.middle(), a.axis()).size();
            (a.tip + flank.first().map_or(b.pitch - 1.25 * b.module, |p| p.0) - g).max(b.tip + root - g).max(0.0)
        }
        _ => 0.0,
    }
}

fn env_clashes(gears: &[Gear], meshes: &[Mesh], groups: &[usize], name: &dyn Fn(usize) -> String, faults: &mut Vec<String>) -> usize {
    let mut n = 0_usize;
    for i in 0..gears.len() {
        for j in (i + 1)..gears.len() {
            let (Some(a), Some(b)) = (gears.get(i), gears.get(j)) else { continue };
            if a.body == b.body || groups.get(a.body) == groups.get(b.body) || !near(a.axis().dot(b.axis()).abs(), 1.0, 1e-6) { continue; }
            if meshes.iter().any(|m| (m.a == i && m.b == j) || (m.a == j && m.b == i)) { continue; }
            let ((a0, a1), (b0, b1)) = (span_on(a, a.axis()), span_on(b, a.axis()));
            if a1.min(b1) <= a0.max(b0) + 1e-3 { continue; }
            n += 1;
            let gap = across(a.middle(), b.middle(), a.axis()).size();
            if gap + TOL_K * a.module.min(b.module) < a.tip + b.tip {
                faults.push(format!("the swept teeth of `{}` and `{}` collide by {:.3} mm", name(a.body), name(b.body), a.tip + b.tip - gap));
            }
        }
    }
    n
}

fn seat_span(design: &Design, bodies: &[Body], spin: &Spin, gears: &[Gear], held: &Held, grp: usize) -> (f64, f64) {
    let mm = |v: &[f64]| {
        let (lo, hi) = (v.iter().copied().reduce(f64::min)?, v.iter().copied().reduce(f64::max)?);
        (hi - lo > 1e-3).then_some((lo, hi))
    };
    let mut seats = Vec::new();
    for b in bodies {
        if !spin.parts.iter().any(|p| { let bs = p.split('#').next().unwrap_or(p); bs == b.path || bs.starts_with(&format!("{}.", b.path)) }) { continue; }
        for lf in &b.leaves {
            if design.at(&lf.path).and_then(|n| n.hint("cad", "ring")).and_then(Value::text) == Some("inner") {
                let (lo, hi) = lf.shape.outline().bounds();
                seats.push((lf.pose.apply(V3::X * f64::midpoint(lo.0, hi.0)) - spin.at).dot(spin.axis));
            }
        }
    }
    if let Some(s) = mm(&seats) { return s; }
    let o = spin.at.dot(spin.axis);
    let fb: Vec<f64> = gears.iter().filter(|g| held.group(g.body) == grp).flat_map(|g| { let (l, h) = span_on(g, spin.axis); [l - o, h - o] }).collect();
    mm(&fb).unwrap_or((-1.0, 1.0))
}

fn equilibrium(design: &Design, bodies: &[Body], gears: &[Gear], meshes: &[Mesh], turning: &mut [(usize, Spin)], speeds: &[Option<f64>], held: &Held) {
    let idx = |g: &Gear| turning.iter().position(|(k, _)| *k == held.group(g.body));
    let Some(root) = (0..turning.len()).find(|i| speeds.get(*i).copied().flatten() == Some(1.0)) else { return };
    let (mut adj, mut cnt) = (vec![Vec::new(); turning.len()], BTreeMap::new());
    for m in meshes {
        let (Some(a), Some(b)) = (gears.get(m.a).and_then(idx), gears.get(m.b).and_then(idx)) else { continue };
        if a == b { continue; }
        if let Some(l) = adj.get_mut(a) { l.push(b); }
        if let Some(l) = adj.get_mut(b) { l.push(a); }
        *cnt.entry((a.min(b), a.max(b))).or_insert(0_u32) += 1;
    }
    let (mut dist, mut q) = (vec![None; turning.len()], VecDeque::from([root]));
    if let Some(s) = dist.get_mut(root) { *s = Some(0_usize); }
    while let Some(u) = q.pop_front() {
        let nd = dist.get(u).copied().flatten().unwrap_or(0) + 1;
        for &v in adj.get(u).into_iter().flatten() {
            if let Some(s) = dist.get_mut(v) && s.is_none() { *s = Some(nd); q.push_back(v); }
        }
    }
    let mut loads: Vec<Vec<(V3, V3)>> = vec![Vec::new(); turning.len()];
    for m in meshes {
        let (Some(ga), Some(gb)) = (gears.get(m.a), gears.get(m.b)) else { continue };
        let (Some(ia), Some(ib)) = (idx(ga), idx(gb)) else { continue };
        let (Some(da), Some(db)) = (dist.get(ia).copied().flatten(), dist.get(ib).copied().flatten()) else { continue };
        if ia == ib || da == db { continue; }
        let [oa, ob] = m.out;
        let (u, v, drv, ou) = if da < db { (ia, ib, ga, oa) } else { (ib, ia, gb, ob) };
        let (Some(w), Some((_, su))) = (speeds.get(u).copied().flatten(), turning.get(u)) else { continue };
        let rm = drv.pitch * 1e-3;
        if rm <= 1e-9 { continue; }
        let ft = (1.0 / f64::from(cnt.get(&(u.min(v), u.max(v))).copied().unwrap_or(1))) / w.abs().max(1e-12) / rm;
        let sgn = (w * su.axis.dot(drv.axis())).signum();
        let tb = match drv.form { Form::Straight { rate, .. } => rate * drv.pitch, _ => 0.0 };
        let f = drv.axis().cross(ou).unit() * (-sgn * ft) + drv.axis() * (sgn * ft * tb) - ou * (ft * TAN_AN * tb.hypot(1.0));
        if let Some(l) = loads.get_mut(u) { l.push((m.at, f)); }
        if let Some(l) = loads.get_mut(v) { l.push((m.at, -f)); }
    }
    for (i, (grp, sp)) in turning.iter_mut().enumerate() {
        let Some(list) = loads.get(i).filter(|l| !l.is_empty()) else { continue };
        let (ax, mut fe, mut me) = (sp.axis, V3::default(), V3::default());
        for &(at, f) in list { fe = fe + f; me = me + ((at - sp.at) * 1e-3).cross(f); }
        let (xa, xb) = seat_span(design, bodies, sp, gears, held, *grp);
        let (xam, xbm) = (xa * 1e-3, xb * 1e-3);
        if (xbm - xam).abs() < 1e-9 { continue; }
        let fa = fe.dot(ax);
        let (fp, mp) = (fe - ax * fa, me - ax * me.dot(ax));
        let rb = (ax.cross(mp) + fp * xam) * (1.0 / (xbm - xam));
        let ra = -fp - rb - ax * fa;
        let mt = me + (ax * xam).cross(ra) + (ax * xbm).cross(rb);
        sp.axial = fa;
        sp.reactions = [ra, rb];
        sp.force_error = (fe + ra + rb).size();
        sp.moment_error = (mt - ax * mt.dot(ax)).size();
    }
}

fn rolling(design: &Design, bodies: &[Body]) -> Vec<Roll> {
    bodies.iter().flat_map(|b| b.leaves.iter().filter_map(move |lf| {
        let f = element(design, lf)?;
        let sh = f.size * 2.0 * f.slope.cos() / (2.0 * f.circle);
        Some(Roll { path: named(b, lf), count: f.count, cage: (1.0 - sh) / 2.0, spin: f.circle / (2.0 * f.size) * sh.mul_add(-sh, 1.0) })
    })).collect()
}

impl Motion {
    #[must_use]
    pub fn speed_of(&self, part: &str) -> Option<f64> {
        self.turning.iter().find(|s| s.parts.iter().any(|p| { let b = p.split('#').next().unwrap_or(p); b == part || b.ends_with(&format!(".{part}")) }))?.speed
    }
    #[must_use]
    pub fn ratio(&self, from: &str, to: &str) -> Option<f64> {
        let (a, b) = (self.speed_of(from)?, self.speed_of(to)?);
        (b.abs() > 1e-12).then_some(a / b)
    }
    pub(crate) fn runs(&self, [one, two]: &[String; 2]) -> Result<(), MachineError> {
        let h = |b: &str, g: &str| { let b = b.split('#').next().unwrap_or_default(); g.strip_prefix(b).is_some_and(|r| r.is_empty() || r.starts_with('.')) };
        if self.pairs.iter().any(|p| (h(&p.a, one) && h(&p.b, two)) || (h(&p.a, two) && h(&p.b, one))) { return Ok(()); }
        Err(MachineError::Design(format!("`{one}` and `{two}` do not mesh where they stand; the tips of two bevel gears meet in one point and their cones add up to the angle between the shafts, and a worm crosses its wheel at a right angle, half of both pitch diameters away, all with one module")))
    }
    pub(crate) fn of(design: &Design, bodies: &[Body]) -> Self {
        let mut gears = gears(design, bodies);
        let meshes = meshed(&mut gears);
        let held = Held::read(design, bodies);
        let nm = |i: usize| bodies.get(i).map_or_else(String::new, |o| o.path.clone());
        let mut trn: Vec<(usize, Spin)> = Vec::new();
        for (g, at, axis) in gears.iter().map(|g| (held.group(g.body), g.middle(), g.axis())).chain(held.rings()) {
            if !held.stands(g) && !trn.iter().any(|(k, _)| *k == g) {
                let z = V3::default();
                trn.push((g, Spin { parts: held.names(g), at, axis, speed: None, axial: 0.0, reactions: [z, z], force_error: 0.0, moment_error: 0.0 }));
            }
        }
        let home = |g: &Gear| trn.iter().enumerate().find(|(_, (k, _))| *k == held.group(g.body)).map(|(i, (_, s))| (i, s.axis.dot(g.axis()).signum()));
        let (mut flt, mut lnk) = (Vec::new(), Vec::new());
        for (mi, m) in meshes.iter().enumerate() {
            let (Some(ga), Some(gb)) = (gears.get(m.a), gears.get(m.b)) else { continue };
            if let (Some((a, s1)), Some((b, s2))) = (home(ga), home(gb)) {
                if a == b { flt.push(format!("the teeth of `{}` and `{}` are fixed to the same shaft and lock it", nm(ga.body), nm(gb.body))); }
                else { lnk.push((mi, a, b, m.ratio * s1 * s2)); }
            }
        }
        let mut spd = vec![None; trn.len()];
        if let Some(f) = lnk.first().and_then(|l| spd.get_mut(l.1)) { *f = Some(1.0); }
        for _ in 0..lnk.len() {
            for &(_, a, b, r) in &lnk {
                let (i, w) = match (spd.get(a).copied().flatten(), spd.get(b).copied().flatten()) {
                    (Some(w), None) => (b, w * r),
                    (None, Some(w)) if r.abs() > 1e-12 => (a, w / r),
                    _ => continue,
                };
                if let Some(s) = spd.get_mut(i) { *s = Some(w); }
            }
        }
        for &(mi, a, b, r) in &lnk {
            if let (Some(wa), Some(wb)) = (spd.get(a).copied().flatten(), spd.get(b).copied().flatten()) {
                let want = wa * r;
                if (want - wb).abs() / want.abs().max(wb.abs()).max(1e-12) > RTOL
                    && let Some((ga, gb)) = meshes.get(mi).and_then(|m| Some((gears.get(m.a)?, gears.get(m.b)?)))
                { flt.push(format!("the gear train binds between `{}` and `{}`: ratio mismatch {want:.4} vs {wb:.4}", nm(ga.body), nm(gb.body))); }
            }
        }
        for ((_, s), w) in trn.iter_mut().zip(&spd) { s.speed = *w; }
        equilibrium(design, bodies, &gears, &meshes, &mut trn, &spd, &held);
        let mut sc = 0_usize;
        for m in &meshes {
            let (Some(a), Some(b)) = (gears.get(m.a), gears.get(m.b)) else { continue };
            if !m.fits {
                flt.push(format!("the teeth of `{}` and `{}` cut into each other: two gears side by side lean opposite ways by the same angle", nm(a.body), nm(b.body)));
                continue;
            }
            sc += 1;
            let p = swept_pen(a, b, m);
            if p > TOL_K * a.module.min(b.module) { flt.push(format!("the swept teeth of `{}` and `{}` clash by {p:.3} mm during rotation", nm(a.body), nm(b.body))); }
        }
        let grp: Vec<usize> = (0..bodies.len()).map(|i| held.group(i)).collect();
        sc += env_clashes(&gears, &meshes, &grp, &nm, &mut flt);
        let pairs = meshes.iter().filter_map(|m| { let (a, b) = (gears.get(m.a)?, gears.get(m.b)?); Some(Pair { a: nm(a.body), b: nm(b.body), teeth: (a.teeth, b.teeth), ratio: m.ratio }) }).collect();
        let mv: Vec<usize> = trn.iter().map(|(g, _)| *g).collect();
        Self { pairs, faults: flt, rolls: rolling(design, bodies), standing: held.standing(), unsaid: held.unsaid(&mv), turning: trn.into_iter().map(|(_, s)| s).collect(), swept_checks: sc }
    }
}
