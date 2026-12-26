mod grid;
mod paint;
#[cfg(test)]
#[path = "zoom.test.rs"]
mod tests;

use super::page::{Mark, Plot, Step};
use super::png::sheet_plot;
use crate::flat::{Box2, Ink, P2, Path2};
use crate::paper::{Item, Sheet, TABLE, TITLE, Words};
use grid::{CHANNELS, Grid, Sample, f64_from_usize, usize_from};

const MAX_ZONES: usize = 6;
const MAX_IOU: f64 = 0.15;
const SMALL_ARC_R: f64 = 25.0;
const SHORT_THIN_LEN: f64 = 20.0;
const MIN_WIN: f64 = 32.0;
const MAX_WIN: f64 = 75.0;
const MIN_SCORE: f64 = 4.0;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Zone {
    pub index: usize,
    pub low: P2,
    pub high: P2,
    pub score: f64,
    pub label: String,
}

struct Title {
    text: String,
    at: P2,
    height: f64,
}

struct Collector {
    samples: Vec<Sample>,
    titles: Vec<Title>,
    bounds: Option<Box2>,
    exclude: Option<Box2>,
    clip: Option<Box2>,
}

impl Collector {
    const fn new(exclude: Option<Box2>, clip: Option<Box2>) -> Self {
        Self {
            samples: Vec::new(),
            titles: Vec::new(),
            bounds: None,
            exclude,
            clip,
        }
    }

    fn allowed(&self, p: P2) -> bool {
        if !p.x.is_finite() || !p.y.is_finite() {
            return false;
        }
        if self.clip.is_some_and(|c| !c.holds(p)) {
            return false;
        }
        !self.exclude.is_some_and(|e| e.holds(p))
    }

    fn add(&mut self, p: P2, channel: usize, weight: f64) {
        if weight <= 0.0 || !self.allowed(p) {
            return;
        }
        let dot = Box2 { low: p, high: p };
        self.bounds = Some(self.bounds.map_or(dot, |b| b.joined(dot)));
        self.samples.push(Sample { p, channel, weight });
    }

    fn add_segment(&mut self, a: P2, b: P2, channel: usize, weight: f64) {
        let len = a.to(b);
        if !len.is_finite() {
            return;
        }
        self.add(a, channel, weight * 0.5);
        self.add(b, channel, weight * 0.5);
        if len > 1e-3 {
            let steps = usize_from(len / 12.0).clamp(1, 16);
            for i in 1..steps {
                let t = f64_from_usize(i) / f64_from_usize(steps);
                self.add(a.mix(b, t), channel, weight * 0.35);
            }
        }
    }

    fn add_arc(&mut self, center: P2, radius: f64, from: f64, sweep: f64, ch: usize, w: f64) {
        if !radius.is_finite() || !sweep.is_finite() {
            return;
        }
        let steps = usize_from(radius.abs() * sweep.abs() / 8.0).clamp(4, 24);
        for i in 0..=steps {
            let t = f64_from_usize(i) / f64_from_usize(steps);
            self.add(center.polar(radius, sweep.mul_add(t, from)), ch, w * 0.4);
        }
        if radius <= SMALL_ARC_R {
            self.add(center, 3, 6.0);
        }
    }

    fn add_ellipse(
        &mut self,
        (center, major, ratio): (P2, P2, f64),
        (from, sweep): (f64, f64),
        (ch, w): (usize, f64),
    ) {
        if !ratio.is_finite() || !sweep.is_finite() {
            return;
        }
        let rx = major.to(P2::default());
        let ry = rx * ratio.abs();
        for i in 0..=12_usize {
            let t = f64_from_usize(i) / 12.0;
            let (sin, cos) = sweep.mul_add(t, from).sin_cos();
            let p = center.along(major, cos).along(major.left(), ratio * sin);
            self.add(p, ch, w * 0.4);
        }
        if rx.max(ry) <= SMALL_ARC_R {
            self.add(center, 3, 5.0);
        }
    }

    fn add_path(&mut self, ink: Ink, path: &Path2) {
        let (ch, base) = match ink {
            Ink::Outline => (0, 3.0),
            Ink::Thin | Ink::Cut | Ink::Phantom => (1, 3.5),
            Ink::Hidden => (1, 2.5),
            Ink::Hatch => (2, 1.5),
            Ink::Center => (3, 1.5),
            Ink::Dim | Ink::Text | Ink::Frame => return,
        };
        match path {
            Path2::Line(a, b) => {
                let bonus = if matches!(ink, Ink::Thin | Ink::Hidden) && a.to(*b) <= SHORT_THIN_LEN
                {
                    2.0
                } else {
                    0.0
                };
                self.add_segment(*a, *b, ch, base + bonus);
            }
            Path2::Arc {
                center,
                radius,
                from,
                sweep,
            } => self.add_arc(*center, *radius, *from, *sweep, ch, base),
            Path2::Ellipse {
                center,
                major,
                ratio,
                from,
                sweep,
            } => self.add_ellipse((*center, *major, *ratio), (*from, *sweep), (ch, base)),
            Path2::Bend(points) => {
                let stride = (points.len() / 24).max(1);
                for (p, _) in points.iter().step_by(stride) {
                    self.add(*p, ch, base * 0.5);
                }
            }
            Path2::Poly(points) => {
                let stride = (points.len() / 24).max(1);
                for p in points.iter().step_by(stride) {
                    self.add(*p, ch, base * 0.5);
                }
            }
        }
    }

    fn add_title(&mut self, words: &Words) {
        let text = words.text.split_whitespace().collect::<Vec<_>>().join(" ");
        if words.height >= 4.0
            && !text.is_empty()
            && text.chars().count() <= 24
            && self.allowed(words.at)
        {
            self.titles.push(Title {
                text,
                at: words.at,
                height: words.height,
            });
        }
    }

    fn add_item(&mut self, item: &Item) {
        match item {
            Item::Stroke(stroke) => self.add_path(stroke.ink, &stroke.path),
            Item::Hatch(hatch) => {
                let mult = if hatch.cross { 1.5 } else { 1.0 };
                for ring in &hatch.loops {
                    let stride = (ring.len() / 24).max(1);
                    for (p, _) in ring.iter().step_by(stride) {
                        self.add(*p, 2, 4.0 * mult);
                    }
                    if let Some(area) = Box2::around(ring.iter().map(|(p, _)| *p)) {
                        self.add(area.low.mix(area.high, 0.5), 2, 3.0 * mult);
                    }
                }
            }
            Item::Fill(points) | Item::Shade { points, .. } => {
                if let Some(area) = Box2::around(points.iter().copied()) {
                    self.add(area.low.mix(area.high, 0.5), 0, 0.5);
                }
            }
            Item::Words(words) => self.add_title(words),
            Item::Sign(sign) if sign.name != TITLE && sign.name != TABLE => {
                for part in sign.placed() {
                    self.add_item(&part);
                }
            }
            Item::Sign(_)
            | Item::Dim(_)
            | Item::Lead(_)
            | Item::Angle(_)
            | Item::Radius(_)
            | Item::Arrow { .. } => {}
        }
    }

    fn add_mark(&mut self, mark: &Mark) {
        match mark {
            Mark::Line { steps, width, dash } => self.add_mark_line(steps, *width, dash),
            Mark::Text(words, _) => self.add_title(words),
            Mark::Area(_)
            | Mark::EvenOdd(_)
            | Mark::Letters { .. }
            | Mark::Shade { .. }
            | Mark::Clip(_)
            | Mark::Free => {}
        }
    }

    fn add_mark_line(&mut self, steps: &[Step], width: f64, dash: &[f64]) {
        let (ch, base) = if !dash.is_empty() {
            (1, 2.5)
        } else if width >= 0.30 {
            (0, 3.0)
        } else {
            (1, 2.5)
        };
        let mut cur: Option<P2> = None;
        for step in steps {
            match *step {
                Step::Move(p) => cur = Some(p),
                Step::Line(p) => {
                    if let Some(a) = cur {
                        self.add_segment(a, p, ch, base);
                    }
                    cur = Some(p);
                }
                Step::Curve(a, b, p) => {
                    if let Some(start) = cur {
                        let mid = start.mix(a, 0.5).mix(b.mix(p, 0.5), 0.5);
                        self.add(mid, ch, base * 0.5);
                        self.add(p, ch, base * 0.5);
                        let chord = start.to(p);
                        if chord > 0.5 && chord <= SMALL_ARC_R * 2.0 {
                            self.add(mid, 3, 2.5);
                        }
                    }
                    cur = Some(p);
                }
                Step::Close => {}
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Candidate {
    low: P2,
    high: P2,
    score: f64,
    comp: Option<usize>,
}

fn score_channels([a, b, c, d]: [f64; CHANNELS]) -> f64 {
    let raw = a + b + c + d;
    if raw < MIN_SCORE {
        return 0.0;
    }
    let kinds = [a, b, c, d].into_iter().filter(|&v| v > 0.25).count();
    raw * 0.35_f64.mul_add(f64_from_usize(kinds.saturating_sub(1)), 1.0)
}

fn iou(a_low: P2, a_high: P2, b_low: P2, b_high: P2) -> f64 {
    let ix = (a_high.x.min(b_high.x) - a_low.x.max(b_low.x)).max(0.0);
    let iy = (a_high.y.min(b_high.y) - a_low.y.max(b_low.y)).max(0.0);
    let inter = ix * iy;
    if inter <= 0.0 {
        return 0.0;
    }
    let area_a = (a_high.x - a_low.x).max(0.0) * (a_high.y - a_low.y).max(0.0);
    let area_b = (b_high.x - b_low.x).max(0.0) * (b_high.y - b_low.y).max(0.0);
    let union = area_a + area_b - inter;
    if union > 0.0 { inter / union } else { 0.0 }
}

fn view_title(titles: &[Title], comp_box: Option<Box2>, center: P2) -> Option<&str> {
    let mut best: Option<(f64, &str)> = None;
    for title in titles {
        if !title.text.chars().any(char::is_alphanumeric) {
            continue;
        }
        let dist = match comp_box {
            Some(b) => {
                let near_x = title.at.x >= b.low.x - 15.0 && title.at.x <= b.high.x + 15.0;
                let near_y = title.at.y >= b.low.y - 20.0 && title.at.y <= b.high.y + 30.0;
                if !near_x || !near_y {
                    continue;
                }
                let mid_x = f64::midpoint(b.low.x, b.high.x);
                let bias = if title.at.y >= b.high.y - 5.0 {
                    0.0
                } else {
                    40.0
                };
                (title.at.x - mid_x).hypot(title.at.y - b.high.y) + bias - title.height
            }
            None => title.at.to(center),
        };
        if best.is_none_or(|(best_d, _)| dist < best_d) {
            best = Some((dist, title.text.as_str()));
        }
    }
    best.map(|(_, text)| text)
}

fn format_zone_label(index: usize, view: Option<&str>, low: P2, high: P2, scale: f64) -> String {
    let inv = if scale.is_finite() && scale > 1e-6 {
        1.0 / scale
    } else {
        1.0
    };
    let (w, h) = (
        ((high.x - low.x) * inv).round(),
        ((high.y - low.y) * inv).round(),
    );
    let (x, y) = (low.x.round(), low.y.round());
    match view {
        Some(name) if !name.is_empty() => {
            format!("Z{index} [{name}] {x:.0},{y:.0} {w:.0}x{h:.0}mm")
        }
        _ => format!("Z{index} {x:.0},{y:.0} {w:.0}x{h:.0}mm"),
    }
}

fn pick_diverse(candidates: &[Candidate]) -> Vec<Candidate> {
    let mut picked: Vec<Candidate> = Vec::with_capacity(MAX_ZONES);
    let mut seen_comp: Vec<usize> = Vec::new();
    let disjoint = |cand: &Candidate, chosen: &[Candidate]| {
        chosen
            .iter()
            .all(|one| iou(cand.low, cand.high, one.low, one.high) < MAX_IOU)
    };
    for cand in candidates {
        if picked.len() >= MAX_ZONES {
            break;
        }
        if let Some(comp) = cand.comp
            && !seen_comp.contains(&comp)
            && disjoint(cand, &picked)
        {
            seen_comp.push(comp);
            picked.push(*cand);
        }
    }
    for cand in candidates {
        if picked.len() >= MAX_ZONES {
            break;
        }
        if disjoint(cand, &picked) {
            picked.push(*cand);
        }
    }
    picked.sort_by(|a, b| b.score.total_cmp(&a.score));
    picked
}

fn select_zones(collector: Collector, [pw, ph]: [f64; 2], scale: f64) -> Vec<Zone> {
    let Some(bounds) = collector.bounds else {
        return Vec::new();
    };
    let span = (bounds.high.x - bounds.low.x).max(bounds.high.y - bounds.low.y);
    if collector.samples.is_empty() || span <= 1e-3 {
        return Vec::new();
    }
    let win = (pw.min(ph).max(1.0) * 0.12)
        .clamp(MIN_WIN, MAX_WIN)
        .min(span.max(8.0));
    let cell = (win / 4.0).clamp(4.0, 20.0);
    let grid = Grid::build(bounds, cell, &collector.samples);
    let wx = usize_from((win / grid.cell).round()).clamp(1, grid.nx);
    let wy = usize_from((win / grid.cell).round()).clamp(1, grid.ny);
    let (owner, comp_boxes) = grid.components();
    let mut candidates = Vec::new();
    for y0 in 0..=grid.ny - wy {
        for x0 in 0..=grid.nx - wx {
            let (x1, y1) = (x0 + wx, y0 + wy);
            let score = score_channels(grid.window_sum(x0, y0, x1, y1));
            if score <= 0.0 {
                continue;
            }
            let low = P2::new(
                f64_from_usize(x0)
                    .mul_add(grid.cell, grid.low.x)
                    .clamp(0.0, pw),
                f64_from_usize(y0)
                    .mul_add(grid.cell, grid.low.y)
                    .clamp(0.0, ph),
            );
            let high = P2::new(
                f64_from_usize(x1)
                    .mul_add(grid.cell, grid.low.x)
                    .clamp(0.0, pw),
                f64_from_usize(y1)
                    .mul_add(grid.cell, grid.low.y)
                    .clamp(0.0, ph),
            );
            if high.x - low.x > 1e-3 && high.y - low.y > 1e-3 {
                candidates.push(Candidate {
                    low,
                    high,
                    score,
                    comp: grid.peak_component(&owner, x0, y0, x1, y1),
                });
            }
        }
    }
    candidates.sort_by(|a, b| b.score.total_cmp(&a.score));
    pick_diverse(&candidates)
        .into_iter()
        .enumerate()
        .map(|(i, cand)| {
            let index = i + 1;
            let comp_box = cand.comp.and_then(|id| comp_boxes.get(id).copied());
            let title = view_title(&collector.titles, comp_box, cand.low.mix(cand.high, 0.5));
            Zone {
                index,
                low: cand.low,
                high: cand.high,
                score: cand.score,
                label: format_zone_label(index, title, cand.low, cand.high, scale),
            }
        })
        .collect()
}

#[must_use]
pub(crate) fn pick_zones(sheet: &Sheet) -> Vec<Zone> {
    let mut collector = Collector::new(None, None);
    for item in &sheet.items {
        collector.add_item(item);
    }
    select_zones(collector, [sheet.width, sheet.height], sheet.scale)
}

#[must_use]
pub(crate) fn pick_plot_zones(plot: &Plot) -> Vec<Zone> {
    let margin = (plot.width.min(plot.height) * 0.025).clamp(4.0, 15.0);
    let clip = (plot.width > margin * 4.0 && plot.height > margin * 4.0).then_some(Box2 {
        low: P2::new(margin, margin),
        high: P2::new(plot.width - margin, plot.height - margin),
    });
    let exclude = (plot.width >= 200.0 && plot.height >= 140.0).then(|| {
        let tw = (plot.width * 0.45).min(195.0);
        let th = (plot.height * 0.25).min(65.0);
        Box2 {
            low: P2::new(plot.width - tw, 0.0),
            high: P2::new(plot.width, th),
        }
    });
    let mut collector = Collector::new(exclude, clip);
    for mark in &plot.marks {
        collector.add_mark(mark);
    }
    select_zones(collector, [plot.width, plot.height], 1.0)
}

pub fn zoom_png(sheet: &Sheet) -> Result<Vec<u8>, String> {
    let zones = pick_zones(sheet);
    let plot = sheet_plot(sheet);
    paint::render_contact_sheet(&plot, &zones, sheet.look.shade_tints())
}

pub fn zoom_plot_png(plot: &Plot, tints: &[[f32; 3]]) -> Result<Vec<u8>, String> {
    let zones = pick_plot_zones(plot);
    paint::render_contact_sheet(plot, &zones, tints)
}
