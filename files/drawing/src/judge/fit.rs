use arc_cad::{Ink, P2, Path2, Stroke};

use crate::ring::{Area, area, extent, far, piece};

const PROBES: u32 = 6;
const STEPS: u32 = 48;
const END: f64 = 1e-3;
const TRIES: usize = 5;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Fit {
    pub(crate) by: P2,
    pub(crate) score: f64,
    pub(crate) recall: f64,
    pub(crate) precision: f64,
    pub(crate) held: f64,
    pub(crate) detail: bool,
}

pub(crate) struct Cover<'s> {
    rows: Vec<(Ink, Area, &'s Path2)>,
    near: f64,
}

pub(crate) fn near(strokes: &[Stroke]) -> f64 {
    let size = super::size(strokes);
    (1.5e-4 * size.x.hypot(size.y)).clamp(0.02, 0.1)
}

impl<'s> Cover<'s> {
    pub(crate) fn new(strokes: &'s [Stroke], near: f64) -> Self {
        let rows = strokes.iter();
        Self {
            rows: rows
                .filter_map(|stroke| Some((stroke.ink, area(&stroke.path)?, &stroke.path)))
                .collect(),
            near,
        }
    }

    pub(crate) fn on(&self, p: P2) -> Option<Ink> {
        let near = self.near;
        let mut found = None;
        for (ink, area, path) in &self.rows {
            if p.x > area.low.x - near
                && p.x < area.high.x + near
                && p.y > area.low.y - near
                && p.y < area.high.y + near
                && far(path, p) < near
            {
                if *ink == Ink::Outline {
                    return Some(Ink::Outline);
                }
                found = Some(*ink);
            }
        }
        found
    }

    pub(crate) fn gaps(&self, path: &Path2, holds: &dyn Fn(Option<Ink>) -> bool) -> Vec<Path2> {
        let open = |t: f64| !holds(self.on(path.at(t)));
        let mut out = Vec::new();
        let place = |step: u32| (f64::from(step) + 0.5) / f64::from(STEPS);
        let edge = |mut from: f64, mut to: f64| {
            let start = open(from);
            for _ in 0..16 {
                let middle = f64::midpoint(from, to);
                if open(middle) == start {
                    from = middle;
                } else {
                    to = middle;
                }
            }
            f64::midpoint(from, to)
        };
        let mut start = if open(place(0)) {
            Some(if open(END) { 0.0 } else { edge(END, place(0)) })
        } else {
            None
        };
        for step in 1..STEPS {
            let (a, b) = (place(step - 1), place(step));
            match (start, open(b)) {
                (Some(from), false) => {
                    out.push((from, edge(a, b)));
                    start = None;
                }
                (None, true) => start = Some(edge(a, b)),
                _ => {}
            }
        }
        let last = place(STEPS - 1);
        let tail = if open(1.0 - END) {
            1.0
        } else {
            edge(last, 1.0 - END)
        };
        out.extend(start.map(|from| (from, tail)));
        let open: f64 = out.iter().map(|(from, to)| to - from).sum();
        if open > 0.7 {
            return vec![path.clone()];
        }
        out.into_iter()
            .map(|(from, to)| piece(path, from, to))
            .filter(|path| path.length() > 2.0 * self.near)
            .collect()
    }
}

fn marks(strokes: &[Stroke], pick: fn(P2) -> f64) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    for stroke in strokes {
        match &stroke.path {
            Path2::Line(a, b) if (pick(*a) - pick(*b)).abs() < 1e-3 => {
                out.push((pick(*a), a.to(*b)));
            }
            Path2::Arc { center, radius, .. } => out.push((pick(*center), *radius)),
            _ => {}
        }
    }
    out
}

fn votes(own: &[Stroke], made: &[Stroke], near: f64, pick: fn(P2) -> f64) -> Vec<f64> {
    let (ours, theirs) = (marks(own, pick), marks(made, pick));
    let mut all: Vec<(f64, f64)> = ours
        .iter()
        .flat_map(|(a, one)| theirs.iter().map(move |(b, two)| (a - b, one.min(*two))))
        .collect();
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut heaps: Vec<(f64, f64)> = Vec::new();
    for (by, weight) in all {
        match heaps.last_mut() {
            Some(last) if by - last.0 < near => last.1 += weight,
            _ => heaps.push((by, weight)),
        }
    }
    heaps.sort_by(|a, b| b.1.total_cmp(&a.1));
    heaps.into_iter().take(TRIES).map(|(by, _)| by).collect()
}

fn held(own: &[Stroke], by: P2, cover: &Cover<'_>) -> (f64, f64) {
    let mut sums = (0.0, 0.0);
    for stroke in own {
        let long = stroke.path.length();
        let mut share = 0.0;
        for step in 0..PROBES {
            let t = (f64::from(step) + 0.5) / f64::from(PROBES);
            let p = stroke.path.at(t).shift(by.x, by.y);
            share += match cover.on(p) {
                Some(ink) if ink == stroke.ink => 1.0,
                Some(_) => 0.6,
                None => 0.0,
            };
        }
        sums.0 += long * share / f64::from(PROBES);
        sums.1 += long;
    }
    sums
}

pub(crate) fn fit(own: &[Stroke], made: &[Stroke]) -> Option<Fit> {
    let near = near(own);
    let one = extent(own.iter().map(|stroke| &stroke.path))?;
    let two = extent(made.iter().map(|stroke| &stroke.path))?;
    let mut across = votes(own, made, near, |p| p.x);
    let mut along = votes(own, made, near, |p| p.y);
    let (p, q) = (one.middle(), two.middle());
    across.extend([one.low.x - two.low.x, one.high.x - two.high.x, p.x - q.x]);
    along.extend([one.low.y - two.low.y, one.high.y - two.high.y, p.y - q.y]);
    let flush = |by: f64, a: (f64, f64), b: (f64, f64)| {
        let ends = [(b.0 + by, a.0), (b.1 + by, a.1)];
        let held = ends.iter().filter(|(p, q)| (p - q).abs() < near).count();
        match held {
            0 => 0.0,
            1 => 0.04,
            _ => 0.12,
        }
    };
    let tidy = |all: &mut Vec<f64>| {
        let mut kept: Vec<f64> = Vec::new();
        for by in all.drain(..) {
            if !kept.iter().any(|own| (own - by).abs() < 0.5 * near) {
                kept.push(by);
            }
        }
        *all = kept;
    };
    tidy(&mut across);
    tidy(&mut along);
    let (ours, theirs) = (Cover::new(own, near), Cover::new(made, near));
    let mut best: Option<(f64, Fit)> = None;
    let mut most: f64 = 0.0;
    for x in &across {
        for y in &along {
            let by = P2::new(*x, *y);
            let sheet = held(own, P2::new(-x, -y), &theirs);
            let part = held(made, by, &ours);
            let total = sheet.1 + part.1;
            let recall = if sheet.1 <= 1e-9 {
                1.0
            } else {
                (sheet.0 / sheet.1).clamp(0.0, 1.0)
            };
            let precision = if part.1 <= 1e-9 {
                1.0
            } else {
                (part.0 / part.1).clamp(0.0, 1.0)
            };
            let score = if total <= 1e-9 {
                1.0
            } else {
                ((sheet.0 + part.0) / total).clamp(0.0, 1.0)
            };
            most = most.max(recall);
            let worth = score
                + flush(*x, (one.low.x, one.high.x), (two.low.x, two.high.x))
                + flush(*y, (one.low.y, one.high.y), (two.low.y, two.high.y));
            if best.is_none_or(|old| worth > old.0 + 1e-9) {
                let fit = Fit {
                    by,
                    score,
                    recall,
                    precision,
                    held: recall,
                    detail: false,
                };
                best = Some((worth, fit));
            }
        }
    }
    let small = one.wide() < 0.9 * two.wide() || one.high() < 0.9 * two.high();
    best.map(|(_, fit)| Fit {
        detail: small && most > 0.97,
        ..fit
    })
}
