use std::f64::consts::SQRT_2;

use super::grid::{Line, finite_box, overlaps};
use crate::check::crossing;
use crate::clash::map::BoxGrid;
use crate::clash::{Page, Plate};
use crate::flat::{Box2, Ink, P2};
use crate::norm::ROW_LEAST;
use crate::paper::{Anchor, Dim, Item, Words, wide};

pub(super) const SLACK: f64 = 0.25;
pub(super) const AROUND: f64 = 0.4;
const OPENED: f64 = 0.02;
const NEAR: f64 = ROW_LEAST - 0.01;
const DENSE_LIMIT: f64 = 1e5;
const MIN_FOR_GRID: usize = 16;

#[derive(Clone, Copy)]
pub(super) struct DimPlate {
    at: P2,
    way: P2,
    half: P2,
    bounds: Box2,
}

impl DimPlate {
    pub(super) fn from_plate(plate: &Plate) -> Self {
        let (bits, _) = plate.bits();
        let [ax, ay, wx, wy, hx, hy] = bits.map(f64::from_bits);
        Self {
            at: P2::new(ax, ay),
            way: P2::new(wx, wy),
            half: P2::new(hx, hy),
            bounds: plate.bounds(),
        }
    }

    pub(super) fn from_words(words: &Words) -> Self {
        let long = wide(&words.text, words.height);
        let (low, high) = words.tall();
        let way = P2::new(words.turn.cos(), words.turn.sin());
        let start = match words.anchor {
            Anchor::Left => long / 2.0,
            Anchor::Middle => 0.0,
            Anchor::Right => -long / 2.0,
        };
        let at = words
            .at
            .along(way, start)
            .along(way.left(), f64::midpoint(low, high));
        let half = P2::new(long / 2.0, (high - low) / 2.0);
        let left = way.left();
        let hx = (half.x * way.x).abs() + (half.y * left.x).abs();
        let hy = (half.x * way.y).abs() + (half.y * left.y).abs();
        let bounds = Box2 {
            low: P2::new(at.x - hx, at.y - hy),
            high: P2::new(at.x + hx, at.y + hy),
        };
        Self {
            at,
            way,
            half,
            bounds,
        }
    }

    #[inline]
    fn reach(&self, way: P2) -> (f64, f64) {
        let half = (self.half.x * self.way.dot(way)).abs()
            + (self.half.y * self.way.left().dot(way)).abs();
        let c = self.at.dot(way);
        (c - half, c + half)
    }

    #[inline]
    fn local(&self, p: P2) -> P2 {
        let off = P2::new(p.x - self.at.x, p.y - self.at.y);
        P2::new(off.dot(self.way), off.dot(self.way.left()))
    }

    #[inline]
    fn meets_with(&self, other: &Self, inset: f64) -> bool {
        if !self.bounds.meets(other.bounds) {
            return false;
        }
        let gap = P2::new(other.at.x - self.at.x, other.at.y - self.at.y);
        let (la, lb) = (self.way.left(), other.way.left());
        let (ax, ay) = (
            (self.half.x - inset).max(0.0),
            (self.half.y - inset).max(0.0),
        );
        let (bx, by) = (
            (other.half.x - inset).max(0.0),
            (other.half.y - inset).max(0.0),
        );
        [self.way, la, other.way, lb].iter().all(|axis| {
            let ra = ax.mul_add(self.way.dot(*axis).abs(), ay * la.dot(*axis).abs());
            let rb = bx.mul_add(other.way.dot(*axis).abs(), by * lb.dot(*axis).abs());
            gap.dot(*axis).abs() < ra + rb
        })
    }

    #[inline]
    fn span(&self, a: P2, b: P2, slack: f64) -> u8 {
        let (hx, hy) = (self.half.x - slack, self.half.y - slack);
        if hx <= 0.0 || hy <= 0.0 {
            return 0;
        }
        let (p, q) = (self.local(a), self.local(b));
        if p.x.abs().min(q.x.abs()) >= hx && p.x * q.x > 0.0 {
            return 0;
        }
        if p.y.abs().min(q.y.abs()) >= hy && p.y * q.y > 0.0 {
            return 0;
        }
        let (mut lo, mut hi) = (0.0_f64, 1.0_f64);
        for (from, to, half) in [(p.x, q.x, hx), (p.y, q.y, hy)] {
            let by = to - from;
            if by.abs() < 1e-9 {
                if from.abs() >= half {
                    return 0;
                }
                continue;
            }
            let (s, t) = ((-half - from) / by, (half - from) / by);
            lo = lo.max(s.min(t));
            hi = hi.min(s.max(t));
        }
        u8::from(lo < hi)
    }
}

struct BasePlate {
    plate: DimPlate,
    guard: u8,
}

struct BaseRule {
    a: P2,
    b: P2,
    ink_center: u8,
}

pub(super) struct BaseIndex {
    plates: Vec<BasePlate>,
    rules: Vec<BaseRule>,
    plate_grid: Option<BoxGrid>,
    rule_grid: Option<BoxGrid>,
    rings: Vec<(Box2, Vec<P2>)>,
}

fn collect_rings(items: &[Item], out: &mut Vec<(Box2, Vec<P2>)>) {
    for item in items {
        match item {
            Item::Hatch(h) => {
                for r in &h.loops {
                    let pts: Vec<P2> = r.iter().map(|(p, _)| *p).collect();
                    if let Some(bounds) = Box2::around(pts.iter().copied()) {
                        out.push((bounds, pts));
                    }
                }
            }
            Item::Sign(s) => collect_rings(&s.placed(), out),
            Item::Angle(a) => collect_rings(&a.parts(), out),
            Item::Radius(r) => collect_rings(&r.parts(), out),
            _ => {}
        }
    }
}

impl BaseIndex {
    pub(super) fn from_page(page: &Page, sources: &[&[Item]]) -> Self {
        let plates: Vec<BasePlate> = page
            .plates
            .iter()
            .map(|p| BasePlate {
                plate: DimPlate::from_plate(p),
                guard: u8::from(p.guard),
            })
            .collect();
        let rules: Vec<BaseRule> = page
            .rules
            .iter()
            .map(|r| BaseRule {
                a: r.a,
                b: r.b,
                ink_center: u8::from(r.ink == Ink::Center),
            })
            .collect();
        let plate_grid = (plates.len() >= MIN_FOR_GRID)
            .then(|| BoxGrid::build(plates.iter().map(|p| p.plate.bounds).collect()));
        let rule_grid = (rules.len() >= MIN_FOR_GRID)
            .then(|| BoxGrid::build(rules.iter().map(|r| Box2::segment(r.a, r.b)).collect()));
        let mut rings = Vec::new();
        for items in sources {
            collect_rings(items, &mut rings);
        }
        Self {
            plates,
            rules,
            plate_grid,
            rule_grid,
            rings,
        }
    }

    fn visit_rules(&self, area: Box2, mut f: impl FnMut(&BaseRule)) {
        if let Some(grid) = &self.rule_grid {
            grid.query(area, |idx| {
                if let Some(r) = self.rules.get(idx) {
                    f(r);
                }
                false
            });
        } else {
            for r in &self.rules {
                if overlaps(Box2::segment(r.a, r.b), area) {
                    f(r);
                }
            }
        }
    }

    fn visit_plates(&self, area: Box2, mut f: impl FnMut(&BasePlate)) {
        if let Some(grid) = &self.plate_grid {
            grid.query(area, |idx| {
                if let Some(p) = self.plates.get(idx) {
                    f(p);
                }
                false
            });
        } else {
            for p in &self.plates {
                if overlaps(p.plate.bounds, area) {
                    f(p);
                }
            }
        }
    }

    fn hatched(&self, p: P2) -> u8 {
        let mut hits = 0_usize;
        for (bounds, r) in &self.rings {
            if !bounds.holds(p) {
                continue;
            }
            for (a, b) in r.iter().zip(r.iter().cycle().skip(1)) {
                if (a.y > p.y) != (b.y > p.y) && p.x < (p.y - a.y) / (b.y - a.y) * (b.x - a.x) + a.x
                {
                    hits += 1;
                }
            }
        }
        u8::from(hits % 2 == 1)
    }

    pub(super) fn struck(&self, plates: &[DimPlate], lines: &[Line]) -> f64 {
        let mut total = 0.0;
        let pad = AROUND * SQRT_2;
        for p in plates {
            self.visit_rules(p.bounds.padded(pad), |r| {
                if p.span(r.a, r.b, -AROUND) != 0 {
                    total += if r.ink_center != 0 { OPENED } else { 1.0 };
                }
            });
            self.visit_plates(p.bounds, |o| {
                let inset = if o.guard != 0 { 0.0 } else { SLACK };
                if p.meets_with(&o.plate, inset) {
                    total += 1.0;
                }
            });
            if self.hatched(p.at) != 0 {
                total += OPENED;
            }
        }
        for &(a, b) in lines {
            self.visit_plates(Box2::segment(a, b).padded(pad), |o| {
                if o.guard == 0 && o.plate.span(a, b, -AROUND) != 0 {
                    total += 1.0;
                }
            });
        }
        total
    }
}

pub(super) struct DimEntry {
    pub(super) word_plate: DimPlate,
    pub(super) plates: Vec<DimPlate>,
    pub(super) lines: Vec<Line>,
    pub(super) turn: f64,
    pub(super) way: P2,
    pub(super) line: P2,
    pub(super) end_a: P2,
    pub(super) end_b: P2,
    pub(super) entry_bounds: Box2,
    pub(super) tight_bounds: Box2,
    pub(super) large_flag: u8,
}

impl DimEntry {
    pub(super) fn empty() -> Self {
        let zero = P2::default();
        let box0 = Box2 {
            low: zero,
            high: zero,
        };
        Self {
            word_plate: DimPlate {
                at: zero,
                way: zero,
                half: zero,
                bounds: box0,
            },
            plates: Vec::with_capacity(2),
            lines: Vec::with_capacity(3),
            turn: 0.0,
            way: zero,
            line: zero,
            end_a: zero,
            end_b: zero,
            entry_bounds: box0,
            tight_bounds: box0,
            large_flag: 0,
        }
    }

    pub(super) fn from_dim(dim: &Dim) -> Self {
        let mut entry = Self::empty();
        entry.reload(dim);
        entry
    }

    pub(super) fn reload(&mut self, dim: &Dim) {
        self.lines.clear();
        self.lines.extend(dim.lines());
        let words = dim.words();
        self.word_plate = DimPlate::from_words(&words);
        self.plates.clear();
        for part in words.split() {
            self.plates.push(DimPlate::from_words(&part));
        }
        let (end_a, end_b) = dim.ends();
        let mut eb = Box2::segment(end_a, end_b).joined(self.word_plate.bounds);
        for p in &self.plates {
            eb = eb.joined(p.bounds);
        }
        for &(a, b) in &self.lines {
            eb = eb.joined(Box2::segment(a, b));
        }
        self.tight_bounds = Box2::segment(end_a, end_b).joined(self.word_plate.bounds);
        self.entry_bounds = eb;
        let max_coord = dim
            .line
            .x
            .abs()
            .max(dim.line.y.abs())
            .max(end_a.x.abs())
            .max(end_a.y.abs())
            .max(end_b.x.abs())
            .max(end_b.y.abs());
        self.large_flag =
            u8::from(!finite_box(eb) || !max_coord.is_finite() || max_coord > DENSE_LIMIT);
        self.turn = dim.turn;
        self.way = P2::new(dim.turn.cos(), dim.turn.sin());
        self.line = dim.line;
        self.end_a = end_a;
        self.end_b = end_b;
    }
}

#[inline]
pub(super) fn dim_struck_pair(cand: &DimEntry, other: &DimEntry) -> f64 {
    let mut total = 0.0;
    let pad = AROUND * SQRT_2;
    for cp in &cand.plates {
        let cp_pad = cp.bounds.padded(pad);
        for &(a, b) in &other.lines {
            if overlaps(cp_pad, Box2::segment(a, b)) && cp.span(a, b, -AROUND) != 0 {
                total += 1.0;
            }
        }
        for op in &other.plates {
            if cp.meets_with(op, SLACK) {
                total += 1.0;
            }
        }
    }
    for &(a, b) in &cand.lines {
        let seg_pad = Box2::segment(a, b).padded(pad);
        for op in &other.plates {
            if overlaps(seg_pad, op.bounds) && op.span(a, b, -AROUND) != 0 {
                total += 1.0;
            }
        }
    }
    total
}

#[inline]
pub(super) fn dim_crosses_pair(cand: &[Line], other: &[Line]) -> u8 {
    for (li, a) in cand.iter().enumerate() {
        for (lj, b) in other.iter().enumerate() {
            if (li > 0 && lj > 0) || crossing(a, b).is_none() {
                continue;
            }
            return 1;
        }
    }
    0
}

#[inline]
fn reach_along(e: &DimEntry, way: P2) -> (f64, f64) {
    let w = e.word_plate.reach(way);
    let (e0, e1) = (e.end_a.dot(way), e.end_b.dot(way));
    (e0.min(e1).min(w.0), e0.max(e1).max(w.1))
}

#[inline]
pub(super) fn tight_pair(cand: &DimEntry, other: &DimEntry) -> u8 {
    if (other.turn - cand.turn).sin().abs() >= 1e-6 {
        return 0;
    }
    let norm = cand.way.left();
    if (other.line.dot(norm) - cand.line.dot(norm)).abs() >= NEAR {
        return 0;
    }
    let own = reach_along(cand, cand.way);
    let theirs = reach_along(other, cand.way);
    u8::from(own.0 < theirs.1 - 0.2 && theirs.0 < own.1 - 0.2)
}

pub(super) const fn tight_pad() -> f64 {
    ROW_LEAST + 0.25
}
