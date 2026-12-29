use crate::ink::flat::{Box2, P2, Path2, bows};
use crate::ink::paper::{Anchor, Item, Lead, Sheet, Words, wide};

const DEGEN_EPS: f64 = 1e-9;
const EPS: f64 = 1e-6;
const DET_EPS: f64 = 1e-12;
const CURVE_STEPS: u32 = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lint2dSeverity {
    Error,
    Warning,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lint2dKind {
    TextOverlap,
    LeaderCrossing,
    OutOfSheetBounds,
    DegenerateLeader,
    NonFiniteGeometry,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Lint2dFinding {
    pub kind: Lint2dKind,
    pub severity: Lint2dSeverity,
    pub message: String,
    pub at_mm: [f64; 2],
    pub suggested_shift_mm: Option<[f64; 2]>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Lint2dPolicy {
    pub min_text_gap_mm: f64,
    pub border_margin_mm: f64,
    pub check_leader_crossings: bool,
    pub max_findings: usize,
}

impl Default for Lint2dPolicy {
    fn default() -> Self {
        Self {
            min_text_gap_mm: 0.4,
            border_margin_mm: 0.0,
            check_leader_crossings: true,
            max_findings: 200,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Lint2dReport {
    pub findings: Vec<Lint2dFinding>,
    pub text_boxes_checked: usize,
    pub leader_segments_checked: usize,
    pub text_overlaps: usize,
    pub leader_crossings: usize,
    pub out_of_bounds: usize,
    pub passed: bool,
}

struct TextBox { src: usize, text: String, center: P2, way: P2, half: P2, aabb: Box2 }
#[derive(Clone, Copy)]
struct Seg { a: P2, b: P2, aabb: Box2 }
fn bad_xy(p: P2) -> [f64; 2] { [if p.x.is_finite() { p.x } else { 0.0 }, if p.y.is_finite() { p.y } else { 0.0 }] }
struct Sink { f: Vec<Lint2dFinding>, errs: usize, oob: usize, cap: usize }
impl Sink {
    fn put(&mut self, kind: Lint2dKind, sev: Lint2dSeverity, message: String, at_mm: [f64; 2], shift: Option<[f64; 2]>) {
        if sev == Lint2dSeverity::Error { self.errs += 1; }
        if kind == Lint2dKind::OutOfSheetBounds { self.oob += 1; }
        if self.f.len() < self.cap { self.f.push(Lint2dFinding { kind, severity: sev, message, at_mm, suggested_shift_mm: shift }); }
    }
    fn err(&mut self, k: Lint2dKind, m: String, at: [f64; 2], s: Option<[f64; 2]>) { self.put(k, Lint2dSeverity::Error, m, at, s); }
    fn bad(&mut self, what: &str, p: P2) { self.err(Lint2dKind::NonFiniteGeometry, format!("bad {what}"), bad_xy(p), None); }
}

struct State { t: Vec<TextBox>, s: Vec<Seg>, b: Vec<(Box2, &'static str)>, src: usize, n: usize }
impl State {
    fn words(&mut self, w: &Words, k: &mut Sink) {
        if !fin_all(&[w.at.x, w.at.y, w.height, w.turn]) { return k.bad("text", w.at); }
        if w.height <= 0.0 || w.text.trim().is_empty() { return; }
        let id = self.src;
        self.src += 1;
        self.t.extend(w.split().iter().filter_map(|p| text_box(p, id)));
    }
    fn pts(&mut self, pts: &[P2], tag: &'static str, k: &mut Sink) {
        if pts.iter().any(|p| !fin(*p)) { k.bad(tag, P2::default()); }
        else if let Some(b) = Box2::around(pts.iter().copied()) { self.b.push((b, tag)); }
    }
    fn path(&mut self, path: &Path2, tag: &'static str, k: &mut Sink) {
        match path {
            Path2::Line(a, b) if fin(*a) && fin(*b) => self.b.push((Box2::spanned(*a, *b), tag)),
            Path2::Line(a, _) => k.bad(tag, *a),
            Path2::Arc { center: c, radius: r, from, sweep } => {
                if !fin_all(&[c.x, c.y, *r, *from, *sweep]) || *r < 0.0 { k.bad(tag, *c); } else { self.curve(path, tag); }
            }
            Path2::Ellipse { center: c, major: m, ratio, from, sweep } => {
                if !fin_all(&[c.x, c.y, m.x, m.y, *ratio, *from, *sweep]) { k.bad(tag, *c); } else { self.curve(path, tag); }
            }
            Path2::Bend(pts) => {
                if pts.iter().any(|(p, b)| !fin(*p) || !b.is_finite()) { return k.bad(tag, P2::default()); }
                let acc = bows(pts).filter_map(|p| sample_box(&p)).fold(Box2::around(pts.iter().map(|(p, _)| *p)), |a, s| Some(a.map_or(s, |b| b.joined(s))));
                if let Some(b) = acc { self.b.push((b, tag)); }
            }
            Path2::Poly(pts) => self.pts(pts, tag, k),
        }
    }
    fn curve(&mut self, p: &Path2, tag: &'static str) {
        if let Some(b) = sample_box(p) { self.b.push((b, tag)); }
    }
    fn lead(&mut self, l: &Lead, k: &mut Sink) {
        if !l.arrow.is_finite() || l.points.iter().any(|p| !fin(*p)) { return k.bad("leader", P2::default()); }
        if let [o] = l.points.as_slice() {
            self.n += 1;
            k.put(Lint2dKind::DegenerateLeader, Lint2dSeverity::Warning, format!("1-pt leader {:.1},{:.1}", o.x, o.y), [o.x, o.y], None);
            return self.b.push((Box2::spanned(*o, *o), "leader"));
        }
        for pair in l.points.windows(2) {
            let [a, b] = *pair else { continue };
            self.n += 1;
            if a.to(b) <= DEGEN_EPS {
                k.put(Lint2dKind::DegenerateLeader, Lint2dSeverity::Warning, format!("0-len leader {:.1},{:.1}", a.x, a.y), [a.x, a.y], None);
            } else {
                let aabb = Box2::spanned(a, b);
                self.b.push((aabb, "leader"));
                self.s.push(Seg { a, b, aabb });
            }
        }
    }
    fn item(&mut self, item: &Item, k: &mut Sink) {
        match item {
            Item::Words(w) => self.words(w, k),
            Item::Stroke(s) => self.path(&s.path, "stroke", k),
            Item::Fill(pts) => self.pts(pts, "fill", k),
            Item::Shade { points, gray } if gray.is_finite() => self.pts(points, "shade", k),
            Item::Shade { .. } => k.bad("shade", P2::default()),
            Item::Arrow { tip, from } if fin(*tip) && fin(*from) => self.b.push((Box2::spanned(*tip, *from), "arrow")),
            Item::Arrow { tip, .. } => k.bad("arrow", *tip),
            Item::Dim(d) => {
                if !fin_all(&[d.a.x, d.a.y, d.b.x, d.b.y, d.line.x, d.line.y, d.turn, d.slide]) { return k.bad("dim", d.line); }
                for (a, b) in d.lines() { if fin(a) && fin(b) { self.b.push((Box2::spanned(a, b), "dim")); } else { k.bad("dim", a); } }
                self.words(&d.words(), k);
            }
            Item::Angle(a) => {
                if !fin_all(&[a.center.x, a.center.y, a.from, a.sweep, a.r, a.starts.0, a.starts.1]) { return k.bad("angle", a.center); }
                a.parts().iter().for_each(|p| self.item(p, k));
            }
            Item::Radius(r) => {
                if !fin_all(&[r.center.x, r.center.y, r.tip.x, r.tip.y, r.text.x, r.text.y, r.turn, r.height, r.arrow]) || r.path.iter().any(|p| !fin(*p)) { return k.bad("radius", r.center); }
                r.parts().iter().for_each(|p| self.item(p, k));
            }
            Item::Lead(l) => self.lead(l, k),
            Item::Hatch(h) => {
                if !fin_all(&[h.turn, h.gap, h.phase, h.origin.x, h.origin.y]) { return k.bad("hatch", h.origin); }
                for r in &h.loops {
                    if r.iter().any(|(p, b)| !fin(*p) || !b.is_finite()) { k.bad("hatch", P2::default()); }
                    else if let Some(b) = Box2::around(r.iter().map(|(p, _)| *p)) { self.b.push((b, "hatch")); }
                }
            }
            Item::Sign(s) => {
                if !fin_all(&[s.at.x, s.at.y, s.turn]) { return k.bad("sign", s.at); }
                s.placed().iter().for_each(|p| self.item(p, k));
            }
        }
    }
}

fn fin(p: P2) -> bool { p.x.is_finite() && p.y.is_finite() }
fn fin_all(vals: &[f64]) -> bool { vals.iter().all(|v| v.is_finite()) }
fn sample_box(path: &Path2) -> Option<Box2> {
    let d = f64::from(CURVE_STEPS);
    Box2::around((0..=CURVE_STEPS).map(|i| path.at(f64::from(i) / d)))
}

fn text_box(w: &Words, src: usize) -> Option<TextBox> {
    let long = wide(&w.text, w.height);
    let (low, high) = w.tall();
    if !fin_all(&[long, low, high]) || w.text.trim().is_empty() { return None; }
    let (sin, cos) = w.turn.sin_cos();
    let way = P2::new(cos, sin);
    let left = way.left();
    let off = match w.anchor { Anchor::Left => long * 0.5, Anchor::Middle => 0.0, Anchor::Right => -long * 0.5 };
    let center = w.at.along(way, off).along(left, f64::midpoint(low, high));
    let half = P2::new((long * 0.5).max(0.0), ((high - low) * 0.5).max(0.0));
    let (hx, hy) = ((half.x * way.x).abs() + (half.y * left.x).abs(), (half.x * way.y).abs() + (half.y * left.y).abs());
    let aabb = Box2 { low: P2::new(center.x - hx, center.y - hy), high: P2::new(center.x + hx, center.y + hy) };
    Some(TextBox { src, text: w.text.clone(), center, way, half, aabb })
}
fn mid(a: P2, b: P2) -> [f64; 2] { [f64::midpoint(a.x, b.x), f64::midpoint(a.y, b.y)] }

fn overlap_mtv(a: &TextBox, b: &TextBox, gap: f64) -> Option<[f64; 2]> {
    let diff = P2::new(b.center.x - a.center.x, b.center.y - a.center.y);
    let (mut best, mut shift) = (f64::INFINITY, [0.0, 0.0]);
    for axis in [a.way, a.way.left(), b.way, b.way.left()] {
        let ra = a.half.x * a.way.dot(axis).abs() + a.half.y * a.way.left().dot(axis).abs();
        let rb = b.half.x * b.way.dot(axis).abs() + b.half.y * b.way.left().dot(axis).abs();
        let dist = diff.dot(axis);
        let pen = (ra + rb + gap) - dist.abs();
        if pen <= EPS { return None; }
        if pen < best {
            best = pen;
            let sign = if dist >= 0.0 { 1.0 } else { -1.0 };
            shift = [axis.x * pen * sign, axis.y * pen * sign];
        }
    }
    Some(shift)
}

fn crossing(one: Seg, two: Seg) -> Option<P2> {
    if one.a.to(two.a) <= EPS || one.a.to(two.b) <= EPS || one.b.to(two.a) <= EPS || one.b.to(two.b) <= EPS { return None; }
    let (rx, ry, sx, sy) = (one.b.x - one.a.x, one.b.y - one.a.y, two.b.x - two.a.x, two.b.y - two.a.y);
    let det = rx.mul_add(sy, -(ry * sx));
    if det.abs() <= DET_EPS { return None; }
    let (dx, dy) = (two.a.x - one.a.x, two.a.y - one.a.y);
    let (u, v) = (dx.mul_add(sy, -(dy * sx)) / det, dx.mul_add(ry, -(dy * rx)) / det);
    (u > EPS && u < 1.0 - EPS && v > EPS && v < 1.0 - EPS).then(|| P2::new(rx.mul_add(u, one.a.x), ry.mul_add(u, one.a.y)))
}

fn oob_shift(a: Box2, lim: Box2) -> Option<[f64; 2]> {
    let f = |lo, hi, alo, ahi| if lo < alo - EPS { alo - lo } else if hi > ahi + EPS { ahi - hi } else { 0.0 };
    let (sx, sy) = (f(a.low.x, a.high.x, lim.low.x, lim.high.x), f(a.low.y, a.high.y, lim.low.y, lim.high.y));
    (sx != 0.0 || sy != 0.0).then_some([sx, sy])
}

fn each_pair<T>(xs: &[T], pad: f64, bb: impl Fn(&T) -> Box2, mut f: impl FnMut(&T, &T)) {
    let mut ord: Vec<usize> = (0..xs.len()).collect();
    ord.sort_by(|&i, &j| xs.get(i).map_or(0.0, |x| bb(x).low.x).total_cmp(&xs.get(j).map_or(0.0, |x| bb(x).low.x)));
    for (p, &i) in ord.iter().enumerate() {
        let Some(a) = xs.get(i) else { continue };
        let ba = bb(a);
        for &j in ord.iter().skip(p + 1) {
            let Some(b) = xs.get(j) else { continue };
            let bx = bb(b);
            if bx.low.x > ba.high.x + pad { break; }
            if ba.high.y + pad >= bx.low.y && bx.high.y + pad >= ba.low.y { f(a, b); }
        }
    }
}

pub(crate) fn audit_sheet_2d(sheet: &Sheet, policy: &Lint2dPolicy) -> Lint2dReport {
    use Lint2dKind::{LeaderCrossing, NonFiniteGeometry, OutOfSheetBounds, TextOverlap};
    let mut k = Sink { f: Vec::new(), errs: 0, oob: 0, cap: policy.max_findings };
    let mut sc = State { t: Vec::new(), s: Vec::new(), b: Vec::new(), src: 0, n: 0 };
    let m = if policy.border_margin_mm.is_finite() { policy.border_margin_mm.max(0.0) } else { k.bad("margin", P2::default()); 0.0 };
    let gap = if policy.min_text_gap_mm.is_finite() { policy.min_text_gap_mm.max(0.0) } else { k.bad("gap", P2::default()); 0.0 };
    let ok = fin_all(&[sheet.width, sheet.height]) && sheet.width > 2.0 * m && sheet.height > 2.0 * m;
    if !ok { k.err(NonFiniteGeometry, format!("bad sheet {}x{}", sheet.width, sheet.height), [0.0, 0.0], None); }
    sheet.items.iter().for_each(|i| sc.item(i, &mut k));
    let mut text_overlaps = 0usize;
    each_pair(&sc.t, gap, |t| t.aabb, |a, b| {
        if a.src != b.src && let Some(s) = overlap_mtv(a, b, gap) {
            text_overlaps += 1;
            let at = mid(a.center, b.center);
            k.err(TextOverlap, format!("\"{}\" overlaps \"{}\"", a.text, b.text), at, Some(s));
        }
    });
    let mut leader_crossings = 0usize;
    if policy.check_leader_crossings {
        each_pair(&sc.s, EPS, |s| s.aabb, |a, b| {
            if let Some(p) = crossing(*a, *b) {
                leader_crossings += 1;
                k.err(LeaderCrossing, format!("cross {:.1},{:.1}", p.x, p.y), [p.x, p.y], None);
            }
        });
    }
    if ok {
        let lim = Box2 { low: P2::new(m, m), high: P2::new(sheet.width - m, sheet.height - m) };
        for t in &sc.t { if let Some(s) = oob_shift(t.aabb, lim) { k.err(OutOfSheetBounds, format!("\"{}\" OOB", t.text), [t.center.x, t.center.y], Some(s)); } }
        for &(b, tag) in &sc.b { if let Some(s) = oob_shift(b, lim) { k.err(OutOfSheetBounds, format!("{tag} OOB"), mid(b.low, b.high), Some(s)); } }
    }
    Lint2dReport { findings: k.f, text_boxes_checked: sc.t.len(), leader_segments_checked: sc.n, text_overlaps, leader_crossings, out_of_bounds: k.oob, passed: k.errs == 0 }
}

#[cfg(test)]
mod tests {
    use super::{Lint2dKind, Lint2dPolicy, audit_sheet_2d};
    use crate::ink::flat::{Ink, P2};
    use crate::ink::paper::{Anchor, Item, Lead, Sheet, Words};

    fn p(x: f64, y: f64) -> P2 { P2::new(x, y) }
    fn w(x: f64, y: f64, text: &str, height: f64) -> Item { Item::Words(Words { at: p(x, y), text: text.to_owned(), height, turn: 0.0, anchor: Anchor::Left, ink: Ink::Text }) }
    fn l(points: Vec<P2>) -> Item { Item::Lead(Lead { points, dot: false, arrow: 2.5 }) }

    #[test]
    fn clean_sheet_passes() {
        let mut s = Sheet::blank(1.0);
        s.items.extend([w(30.0, 40.0, "A", 3.5), w(30.0, 60.0, "B", 3.5), l(vec![p(10.0, 10.0), p(30.0, 10.0)]), l(vec![p(10.0, 20.0), p(30.0, 20.0)])]);
        let r = audit_sheet_2d(&s, &Lint2dPolicy::default());
        assert!(r.passed && r.findings.is_empty() && r.text_boxes_checked == 2 && r.leader_segments_checked == 2);
    }
    #[test]
    fn overlapping_words_shift_resolves() {
        let mut s = Sheet::blank(1.0);
        s.items.extend([w(50.0, 50.0, "LABEL ONE", 4.0), w(52.0, 51.0, "LABEL TWO", 4.0)]);
        let pol = Lint2dPolicy::default();
        let r = audit_sheet_2d(&s, &pol);
        assert!(!r.passed && r.text_overlaps == 1);
        let sh = r.findings.iter().find(|f| f.kind == Lint2dKind::TextOverlap).and_then(|f| f.suggested_shift_mm);
        assert!(sh.is_some());
        if let Some([dx, dy]) = sh {
            assert!(dx.hypot(dy) > 0.0);
            if let Some(Item::Words(tw)) = s.items.get_mut(1) { tw.at = tw.at.shift(dx, dy); }
            let fx = audit_sheet_2d(&s, &pol);
            assert!(fx.passed && fx.text_overlaps == 0);
        }
    }
    #[test]
    fn crossing_leaders_ignore_shared_endpoint() {
        let mut s = Sheet::blank(1.0);
        s.items.extend([l(vec![p(20.0, 20.0), p(60.0, 60.0)]), l(vec![p(20.0, 60.0), p(60.0, 20.0)]), l(vec![p(100.0, 20.0), p(120.0, 40.0)]), l(vec![p(120.0, 40.0), p(140.0, 20.0)])]);
        let r = audit_sheet_2d(&s, &Lint2dPolicy::default());
        assert!(!r.passed && r.leader_crossings == 1);
    }
    #[test]
    fn out_of_bounds_degenerate_and_non_finite() {
        let mut s = Sheet::blank(1.0);
        s.items.extend([w(415.0, 100.0, "OVERFLOW", 4.0), l(vec![p(40.0, 40.0), p(40.0, 40.0)]), w(f64::NAN, 10.0, "BAD", 3.5)]);
        let pol = Lint2dPolicy { border_margin_mm: 5.0, ..Lint2dPolicy::default() };
        let r = audit_sheet_2d(&s, &pol);
        assert!(!r.passed && r.out_of_bounds == 1 && r.findings.iter().any(|f| f.kind == Lint2dKind::DegenerateLeader) && r.findings.iter().any(|f| f.kind == Lint2dKind::NonFiniteGeometry));
    }
}
