mod escape;
mod grid;
pub(crate) mod map;

pub use escape::{Axis, Clash, ESCAPE_MARGIN_MM, Escape};

use std::cell::RefCell;
use std::f64::consts::SQRT_2;

use crate::flat::{Box2, Ink, P2, Path2, Stroke};
use crate::paper::{Anchor, Dim, Item, STACK, Sheet, Words, wide};
use grid::{BoxGrid, Grid};

const AIR: f64 = 15.0;
const CROWD: f64 = 8.0;
const MOVE: &str = "give the size a `shift`, or make room with a larger `sheet` or one more view";
const SLACK: f64 = 0.25;
const AROUND: f64 = 0.4;
const OPENED: f64 = 0.02;
const BENDS: u32 = 48;
const SHORT_CENTER: f64 = 20.0;
const MIN_STUB: f64 = 4.0;
const SECTION_PAD: f64 = 1.5;
const SECTION_OVER: f64 = 200.0;
const HATCH_PENALTY: f64 = 60.0;

#[derive(Clone, Debug)]
pub(crate) struct Plate {
    at: P2,
    way: P2,
    half: P2,
    text: String,
    pub(crate) guard: bool,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Rule {
    pub(crate) a: P2,
    pub(crate) b: P2,
    pub(crate) ink: Ink,
}

pub(crate) fn near(a: P2, b: P2, p: P2) -> f64 {
    let (by, to) = (P2::new(b.x - a.x, b.y - a.y), P2::new(p.x - a.x, p.y - a.y));
    let s = (to.dot(by) / by.dot(by).max(1e-12)).clamp(0.0, 1.0);
    let off = P2::new(by.x.mul_add(-s, to.x), by.y.mul_add(-s, to.y));
    off.dot(off).sqrt()
}

impl Rule {
    pub(crate) fn gap(&self, p: P2) -> f64 {
        near(self.a, self.b, p)
    }
}

#[derive(Default)]
pub(crate) struct Page {
    pub(crate) plates: Vec<Plate>,
    pub(crate) rules: Vec<Rule>,
    rings: Vec<Vec<P2>>,
    grid: RefCell<Option<Grid>>,
}

impl std::fmt::Debug for Page {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Page")
            .field("plates", &self.plates.len())
            .field("rules", &self.rules.len())
            .finish()
    }
}

impl Plate {
    pub(crate) fn new(words: &Words) -> Self {
        let long = wide(&words.text, words.height);
        let (low, high) = words.tall();
        let way = P2::new(words.turn.cos(), words.turn.sin());
        let start = match words.anchor {
            Anchor::Left => long / 2.0,
            Anchor::Middle => 0.0,
            Anchor::Right => -long / 2.0,
        };
        Self {
            at: words
                .at
                .along(way, start)
                .along(way.left(), f64::midpoint(low, high)),
            way,
            half: P2::new(long / 2.0, (high - low) / 2.0),
            text: words.text.replace(STACK, " "),
            guard: false,
        }
    }

    pub(crate) fn section_guard(words: &Words, pad: f64) -> Self {
        let mut plate = Self::new(words);
        plate.half = P2::new(plate.half.x + pad, plate.half.y + pad);
        plate.guard = true;
        plate
    }

    pub(crate) fn reach(&self, way: P2) -> (f64, f64) {
        let half = (self.half.x * self.way.dot(way)).abs()
            + (self.half.y * self.way.left().dot(way)).abs();
        (self.at.dot(way) - half, self.at.dot(way) + half)
    }

    pub(crate) fn bits(&self) -> ([u64; 6], &str) {
        (
            [
                self.at.x.to_bits(),
                self.at.y.to_bits(),
                self.way.x.to_bits(),
                self.way.y.to_bits(),
                self.half.x.to_bits(),
                self.half.y.to_bits(),
            ],
            &self.text,
        )
    }

    pub(crate) fn bounds(&self) -> Box2 {
        let left = self.way.left();
        let hx = (self.half.x * self.way.x).abs() + (self.half.y * left.x).abs();
        let hy = (self.half.x * self.way.y).abs() + (self.half.y * left.y).abs();
        Box2 {
            low: P2::new(self.at.x - hx, self.at.y - hy),
            high: P2::new(self.at.x + hx, self.at.y + hy),
        }
    }

    pub(crate) fn holds(&self, p: P2, slack: f64) -> bool {
        let p = self.local(p);
        p.x.abs() < self.half.x + slack && p.y.abs() < self.half.y + slack
    }

    fn local(&self, p: P2) -> P2 {
        let off = P2::new(p.x - self.at.x, p.y - self.at.y);
        P2::new(off.dot(self.way), off.dot(self.way.left()))
    }

    pub(crate) fn span(&self, rule: &Rule, slack: f64) -> Option<(f64, f64)> {
        let (p, q) = (self.local(rule.a), self.local(rule.b));
        let past =
            |from: f64, to: f64, half: f64| from.abs().min(to.abs()) >= half && from * to > 0.0;
        if past(p.x, q.x, self.half.x - slack) || past(p.y, q.y, self.half.y - slack) {
            return None;
        }
        let (mut low, mut high) = (0.0_f64, 1.0_f64);
        for (from, to, half) in [
            (p.x, q.x, self.half.x - slack),
            (p.y, q.y, self.half.y - slack),
        ] {
            if half <= 0.0 {
                return None;
            }
            let by = to - from;
            if by.abs() < 1e-9 {
                if from.abs() >= half {
                    return None;
                }
                continue;
            }
            let (s, t) = ((-half - from) / by, (half - from) / by);
            low = low.max(s.min(t));
            high = high.min(s.max(t));
        }
        (low < high).then_some((low, high))
    }

    fn spots(&self) -> [P2; 5] {
        let corner = |x: f64, y: f64| {
            self.at
                .along(self.way, x * self.half.x)
                .along(self.way.left(), y * self.half.y)
        };
        [
            self.at,
            corner(-1.0, -1.0),
            corner(1.0, -1.0),
            corner(1.0, 1.0),
            corner(-1.0, 1.0),
        ]
    }

    pub(crate) fn center(&self) -> P2 {
        self.at
    }

    pub(crate) fn label(&self) -> &str {
        &self.text
    }

    pub(crate) fn meets(&self, other: &Self) -> bool {
        self.meets_with(other, SLACK)
    }

    pub(crate) fn meets_with(&self, other: &Self, inset: f64) -> bool {
        let gap = P2::new(other.at.x - self.at.x, other.at.y - self.at.y);
        let ways = [self.way, self.way.left(), other.way, other.way.left()];
        ways.iter().all(|axis| {
            let reach = |plate: &Self| {
                (plate.half.x - inset).max(0.0).mul_add(
                    plate.way.dot(*axis).abs(),
                    (plate.half.y - inset).max(0.0) * plate.way.left().dot(*axis).abs(),
                )
            };
            gap.dot(*axis).abs() < reach(self) + reach(other)
        })
    }
}

fn chords(path: &Path2, ink: Ink, out: &mut Vec<Rule>) {
    let steps: u32 = if matches!(path, Path2::Line(..)) {
        1
    } else {
        BENDS
    };
    for step in 0..steps {
        let at = |step: u32| path.at(f64::from(step) / f64::from(steps));
        out.push(Rule {
            a: at(step),
            b: at(step + 1),
            ink,
        });
    }
}

impl Page {
    pub(crate) fn of(items: &[Item]) -> Self {
        let mut page = Self::default();
        items.iter().for_each(|i| page.add(i));
        page
    }

    fn indexed<T>(&self, f: impl FnOnce(&Grid) -> T) -> T {
        let mut cell = self.grid.borrow_mut();
        if cell
            .as_ref()
            .is_none_or(|g| g.n_rules != self.rules.len() || g.n_plates != self.plates.len())
        {
            *cell = Some(Grid::build(&self.rules, &self.plates));
        }
        match cell.as_ref() {
            Some(grid) => f(grid),
            None => f(&Grid::build(&self.rules, &self.plates)),
        }
    }

    pub(crate) fn struck(&self, own: &Self) -> f64 {
        let mut total = 0.0;
        self.indexed(|grid| {
            for p in &own.plates {
                grid.rules_in(p.bounds().padded(AROUND * SQRT_2), |r| {
                    if p.span(r, -AROUND).is_some() {
                        total += if r.ink == Ink::Center { OPENED } else { 1.0 };
                    }
                });
                grid.plates_in(p.bounds(), |i| {
                    if self
                        .plates
                        .get(i)
                        .is_some_and(|o| p.meets_with(o, if o.guard { 0.0 } else { SLACK }))
                    {
                        total += 1.0;
                    }
                });
                if self.hatched(p.at) {
                    total += OPENED;
                }
            }
            for r in &own.rules {
                let w = if r.ink == Ink::Center { OPENED } else { 1.0 };
                grid.plates_in(Box2::segment(r.a, r.b).padded(AROUND * SQRT_2), |i| {
                    if self
                        .plates
                        .get(i)
                        .is_some_and(|p| !p.guard && p.span(r, -AROUND).is_some())
                    {
                        total += w;
                    }
                });
            }
        });
        total
    }

    pub(crate) fn crossed(&self) -> f64 {
        let mut total = 0.0;
        self.indexed(|grid| {
            for (index, p) in self.plates.iter().enumerate() {
                let area = p.bounds();
                grid.plates_in(area, |j| {
                    if j > index && self.plates.get(j).is_some_and(|o| p.meets(o)) {
                        total += 1.0;
                    }
                });
                grid.rules_in(area, |r| {
                    if r.ink != Ink::Center && p.span(r, SLACK).is_some() {
                        total += 1.0;
                    }
                });
            }
        });
        total
    }

    fn text(&mut self, words: &Words) {
        self.plates.extend(words.split().iter().map(Plate::new));
    }

    pub(crate) fn guard_sections(&mut self, items: &[Item]) {
        for item in items {
            if let Item::Words(words) = item
                && is_section_mark(words)
            {
                self.plates.push(Plate::section_guard(words, SECTION_PAD));
            }
        }
    }

    pub(crate) fn add(&mut self, item: &Item) {
        match item {
            Item::Stroke(s) => chords(&s.path, s.ink, &mut self.rules),
            Item::Words(w) => self.text(w),
            Item::Dim(d) => {
                self.lines(d);
                self.text(&d.words());
            }
            Item::Lead(l) => l.points.windows(2).for_each(|p| {
                if let [a, b] = *p {
                    self.line(a, b);
                }
            }),
            Item::Arrow { tip, from } => self.line(*tip, *from),
            Item::Fill(pts) => pts
                .iter()
                .zip(pts.iter().cycle().skip(1))
                .for_each(|(a, b)| self.line(*a, *b)),
            Item::Sign(s) => s.placed().iter().for_each(|p| self.add(p)),
            Item::Angle(a) => a.parts().iter().for_each(|p| self.add(p)),
            Item::Radius(r) => r.parts().iter().for_each(|p| self.add(p)),
            Item::Hatch(h) => self
                .rings
                .extend(h.loops.iter().map(|r| r.iter().map(|(p, _)| *p).collect())),
            Item::Shade { .. } => {}
        }
    }

    pub(crate) fn strokes(&mut self, strokes: &[Stroke]) {
        strokes
            .iter()
            .for_each(|s| chords(&s.path, s.ink, &mut self.rules));
    }

    fn hatched(&self, p: P2) -> bool {
        self.rings
            .iter()
            .flat_map(|r| r.iter().zip(r.iter().cycle().skip(1)))
            .filter(|(a, b)| (a.y > p.y) != (b.y > p.y))
            .filter(|(a, b)| p.x < (p.y - a.y) / (b.y - a.y) * (b.x - a.x) + a.x)
            .count()
            % 2
            == 1
    }

    fn line(&mut self, a: P2, b: P2) {
        self.rules.push(Rule {
            a,
            b,
            ink: Ink::Dim,
        });
    }

    fn lines(&mut self, dim: &Dim) {
        dim.lines().into_iter().for_each(|(a, b)| self.line(a, b));
    }

    pub(crate) fn crowd(&self, plate: &Plate) -> f64 {
        let gap = |o: &Plate, way: P2| {
            let (a, b) = (plate.reach(way), o.reach(way));
            (a.0 - b.1).max(b.0 - a.1).max(0.0)
        };
        let mut sum = 0.0;
        self.indexed(|grid| {
            grid.plates_in(plate.bounds().padded(AIR), |i| {
                if let Some(o) = self.plates.get(i) {
                    sum += (1.0 - gap(o, P2::new(1.0, 0.0)).hypot(gap(o, P2::new(0.0, 1.0))) / AIR)
                        .max(0.0);
                }
            });
        });
        CROWD * sum
    }

    pub(crate) fn rules_cost(&self, rules: &[Rule], limit: f64) -> f64 {
        let mut total = 0.0;
        self.indexed(|grid| {
            for rule in rules {
                if total >= limit {
                    break;
                }
                grid.plates_in(Box2::segment(rule.a, rule.b).padded(AROUND * SQRT_2), |i| {
                    if total < limit
                        && let Some(p) = self.plates.get(i)
                        && !p.guard
                        && p.span(rule, -AROUND).is_some()
                    {
                        total += match rule.ink {
                            Ink::Center => 2.0,
                            _ => 8.0,
                        };
                    }
                });
            }
        });
        total
    }

    pub(crate) fn plate_hatched(&self, plate: &Plate) -> bool {
        plate.spots().iter().any(|p| self.hatched(*p))
    }

    pub(crate) fn cost(&self, plate: &Plate) -> f64 {
        let mut sum = if self.plate_hatched(plate) {
            HATCH_PENALTY
        } else {
            0.0
        };
        self.indexed(|grid| {
            grid.plates_in(plate.bounds(), |i| {
                if let Some(o) = self.plates.get(i) {
                    if o.guard {
                        if plate.meets_with(o, 0.0) {
                            sum += SECTION_OVER;
                        }
                    } else if plate.meets(o) {
                        sum += 12.0;
                    }
                }
            });
            grid.rules_in(plate.bounds().padded(AROUND * SQRT_2), |r| {
                if plate.span(r, -AROUND).is_some() {
                    sum += match r.ink {
                        Ink::Outline => 10.0,
                        Ink::Center => 2.0,
                        _ => 8.0,
                    };
                }
            });
        });
        sum
    }
}

pub(crate) fn is_section_mark(words: &Words) -> bool {
    words.ink == Ink::Text
        && !words.text.is_empty()
        && words.text.len() <= 2
        && words.text.bytes().all(|b| b.is_ascii_uppercase())
}

#[must_use]
pub fn clashes(sheet: &Sheet) -> Vec<String> {
    let mut page = Page::default();
    for item in sheet.frame.iter().chain(&sheet.items) {
        page.add(item);
    }
    page.plates
        .retain(|p| p.text.chars().any(char::is_alphanumeric));
    if page.plates.is_empty() {
        return Vec::new();
    }
    let pg = BoxGrid::build(page.plates.iter().map(Plate::bounds).collect());
    let rg = BoxGrid::build(
        page.rules
            .iter()
            .copied()
            .map(|rule| Box2::segment(rule.a, rule.b))
            .collect(),
    );
    let (mut out, mut hits) = (Vec::new(), Vec::new());
    for (index, plate) in page.plates.iter().enumerate() {
        let spot = format!("near {:.0}, {:.0} mm on the sheet", plate.at.x, plate.at.y);
        let area = plate.bounds();
        hits.clear();
        pg.query(area, |j| {
            if j > index && page.plates.get(j).is_some_and(|o| plate.meets(o)) {
                hits.push(j);
            }
            false
        });
        hits.sort_unstable();
        for &j in &hits {
            if let Some(o) = page.plates.get(j) {
                out.push(format!(
                    "the texts \"{}\" and \"{}\" share one place {spot}; {MOVE}",
                    plate.text, o.text
                ));
            }
        }
        let mut first: Option<usize> = None;
        rg.query(area, |j| {
            if first.is_none_or(|b| j < b)
                && page
                    .rules
                    .get(j)
                    .is_some_and(|r| plate.span(r, SLACK).is_some())
            {
                first = Some(j);
            }
            false
        });
        if let Some(r) = first.and_then(|j| page.rules.get(j)) {
            out.push(format!(
                "a {} line runs through the text \"{}\" {spot}; {MOVE}",
                r.ink.layer().to_lowercase(),
                plate.text
            ));
        }
    }
    out
}

fn parted(path: &Path2, (low, high): (f64, f64)) -> Option<Path2> {
    match path {
        Path2::Line(a, b) => Some(Path2::Line(a.mix(*b, low), a.mix(*b, high))),
        Path2::Arc {
            center,
            radius,
            from,
            sweep,
        } => Some(Path2::Arc {
            center: *center,
            radius: *radius,
            from: sweep.mul_add(low, *from),
            sweep: sweep * (high - low),
        }),
        _ => None,
    }
}

fn open_hit(plates: &[Plate], grid: Option<&BoxGrid>, rules: &[Rule], hit: &mut Vec<usize>) {
    hit.clear();
    if let Some(g) = grid {
        for r in rules {
            g.query(Box2::segment(r.a, r.b).padded(SLACK * SQRT_2), |i| {
                if plates.get(i).is_some_and(|p| p.span(r, SLACK).is_some()) {
                    hit.push(i);
                }
                false
            });
        }
        hit.sort_unstable();
        hit.dedup();
    } else {
        hit.extend(plates.iter().enumerate().filter_map(|(i, p)| {
            rules
                .iter()
                .any(|r| p.span(r, SLACK).is_some())
                .then_some(i)
        }));
    }
}

fn cut_pieces(
    plates: &[Plate],
    rules: &[Rule],
    hit: &[usize],
    long: f64,
    gaps: &mut Vec<(f64, f64)>,
) -> Option<Vec<(f64, f64)>> {
    let count = rules.iter().fold(0.0, |n, _| n + 1.0);
    gaps.clear();
    for (s, r) in std::iter::successors(Some(0.0), |s| Some(s + 1.0)).zip(rules) {
        gaps.extend(hit.iter().filter_map(|&i| {
            plates
                .get(i)?
                .span(r, -0.5)
                .map(|(a, b)| ((s + a) / count, (s + b) / count))
        }));
    }
    if gaps.is_empty() {
        return None;
    }
    gaps.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (mut from, mut pieces) = (0.0, Vec::new());
    for (lo, hi) in gaps.iter().copied().chain([(1.0, 1.0)]) {
        let span = (lo - from) * long;
        let end = from <= 1e-9 || lo >= 1.0 - 1e-9;
        if span > 1.0 && (end || span >= MIN_STUB) {
            pieces.push((from, lo));
        }
        from = f64::max(from, hi);
    }
    (!pieces.is_empty() && pieces.iter().all(|(a, b)| (b - a) * long >= MIN_STUB)).then_some(pieces)
}

pub(crate) fn open(items: &mut Vec<Item>) {
    let plates = Page::of(items).plates;
    if plates.is_empty() {
        return;
    }
    let grid =
        (plates.len() >= 16).then(|| BoxGrid::build(plates.iter().map(Plate::bounds).collect()));
    let (mut out, mut rules, mut hit, mut gaps) = (
        Vec::with_capacity(items.len()),
        Vec::new(),
        Vec::new(),
        Vec::new(),
    );
    for item in items.drain(..) {
        let Item::Stroke(stroke) = &item else {
            out.push(item);
            continue;
        };
        let long = stroke.path.length();
        if stroke.ink != Ink::Center
            || long <= SHORT_CENTER
            || parted(&stroke.path, (0.0, 1.0)).is_none()
        {
            out.push(item);
            continue;
        }
        rules.clear();
        chords(&stroke.path, Ink::Center, &mut rules);
        open_hit(&plates, grid.as_ref(), &rules, &mut hit);
        let Some(pieces) = (!hit.is_empty())
            .then(|| cut_pieces(&plates, &rules, &hit, long, &mut gaps))
            .flatten()
        else {
            out.push(item);
            continue;
        };
        for span in pieces {
            if let Some(path) = parted(&stroke.path, span) {
                out.push(Item::Stroke(Stroke {
                    ink: Ink::Center,
                    path,
                }));
            }
        }
    }
    *items = out;
}

#[cfg(test)]
#[path = "clash.test.rs"]
mod tests;
