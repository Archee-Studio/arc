use std::f64::consts::{FRAC_PI_2, TAU};

use arc_cad::{Camera, Ink, P2, Path2};
use arc_solid::V3;

use crate::ink::arc;
use crate::ring::{Hand, area, moved, piece};
use crate::view::View;

pub(super) const TIE: f64 = 5e-3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Sheet {
    Full,
    Bare,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Run {
    First,
    Second,
}

impl Run {
    pub(super) const BOTH: [Self; 2] = [Self::First, Self::Second];

    pub(super) const fn of(self, p: P2) -> f64 {
        match self {
            Self::First => p.x,
            Self::Second => p.y,
        }
    }

    pub(super) const fn other(self) -> Self {
        match self {
            Self::First => Self::Second,
            Self::Second => Self::First,
        }
    }

    pub(super) const fn spot(self, along: f64, across: f64) -> P2 {
        match self {
            Self::First => P2::new(along, across),
            Self::Second => P2::new(across, along),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Wall {
    pub(super) ink: Ink,
    pub(super) run: Run,
    pub(super) at: f64,
    pub(super) low: f64,
    pub(super) high: f64,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Corner {
    pub(super) tip: P2,
    pub(super) center: P2,
    pub(super) r: f64,
}

#[derive(Debug)]
pub(super) struct Sight {
    pub(super) axis: usize,
    pub(super) front: bool,
    pub(super) walls: Vec<Wall>,
    pub(super) bends: Vec<(Ink, Path2)>,
    pub(super) corners: Vec<Corner>,
    pub(super) fog: Vec<Path2>,
}

pub(super) fn part(v: V3, axis: usize) -> f64 {
    match axis {
        0 => v.x,
        1 => v.y,
        _ => v.z,
    }
}

pub(super) const fn plane(axis: usize) -> (usize, usize) {
    match axis {
        0 => (1, 2),
        1 => (0, 2),
        _ => (0, 1),
    }
}

pub(super) fn flat(v: V3, axis: usize) -> P2 {
    let (a, b) = plane(axis);
    P2::new(part(v, a), part(v, b))
}

pub(super) fn looking(camera: &Camera) -> (usize, bool) {
    let axis = (0..3)
        .max_by(|a, b| {
            part(camera.toward, *a)
                .abs()
                .total_cmp(&part(camera.toward, *b).abs())
        })
        .unwrap_or(0);
    (axis, part(camera.toward, axis) > 0.0)
}

fn quarters(path: &Path2) -> Vec<Path2> {
    let Path2::Arc { from, sweep, .. } = path else {
        return vec![path.clone()];
    };
    let mut cuts: Vec<f64> = (-9..=9)
        .map(|step| (f64::from(step).mul_add(FRAC_PI_2, -from)) / sweep)
        .filter(|t| *t > 1e-4 && *t < 1.0 - 1e-4)
        .collect();
    cuts.sort_by(f64::total_cmp);
    let starts = std::iter::once(0.0).chain(cuts.iter().copied());
    let stops = cuts.iter().copied().chain([1.0]);
    starts.zip(stops).map(|(a, b)| piece(path, a, b)).collect()
}

fn legs(path: &Path2) -> Option<(Corner, [Path2; 2])> {
    let Path2::Arc {
        center,
        radius,
        sweep,
        ..
    } = path
    else {
        return None;
    };
    if (sweep.abs() - FRAC_PI_2).abs() > 2e-3 {
        return None;
    }
    let (a, b) = (path.at(0.0), path.at(1.0));
    let tip = P2::new(a.x + b.x - center.x, a.y + b.y - center.y);
    let corner = Corner {
        tip,
        center: *center,
        r: *radius,
    };
    Some((corner, [Path2::Line(a, tip), Path2::Line(tip, b)]))
}

impl Sight {
    pub(super) fn new(view: &View, camera: &Camera, size: V3) -> Self {
        let low = view.area.low;
        let place = |way: V3, from: f64, to: f64| {
            let reach = way.dot(size);
            (if reach < 0.0 { reach } else { 0.0 }) - from + to
        };
        let (axis, front) = looking(camera);
        let go = |p: P2| {
            let at = camera.right * place(camera.right, low.x, p.x)
                + camera.up * place(camera.up, low.y, p.y);
            flat(at, axis)
        };
        let (o, u, v) = (go(low), go(low.shift(1.0, 0.0)), go(low.shift(0.0, 1.0)));
        let turn = (u.x - o.x).mul_add(v.y - o.y, -((u.y - o.y) * (v.x - o.x)));
        let hand = if turn > 0.0 { Hand::Same } else { Hand::Mirror };
        let mut out = Self {
            axis,
            front,
            walls: Vec::new(),
            bends: Vec::new(),
            corners: Vec::new(),
            fog: Vec::new(),
        };
        for stroke in &view.strokes {
            if !matches!(stroke.ink, Ink::Outline | Ink::Hidden) {
                continue;
            }
            let path = moved(&stroke.path, &go, hand);
            match &path {
                Path2::Line(..) | Path2::Arc { .. } => {
                    for one in quarters(&path) {
                        out.take(stroke.ink, one);
                    }
                }
                _ => out.fog.push(path),
            }
        }
        out.single();
        out
    }

    fn single(&mut self) {
        let same = |a: &Path2, b: &Path2| {
            [0.0, 0.5, 1.0]
                .iter()
                .all(|t| crate::ring::far(a, b.at(*t)) < TIE)
        };
        let mut kept: Vec<(Ink, Path2)> = Vec::new();
        let mut bends = std::mem::take(&mut self.bends);
        bends.sort_by_key(|(ink, _)| *ink != Ink::Outline);
        for (ink, path) in bends {
            if !kept
                .iter()
                .any(|(_, own)| same(own, &path) || same(&path, own))
            {
                kept.push((ink, path));
            }
        }
        self.bends = kept;
    }

    fn take(&mut self, ink: Ink, path: Path2) {
        let Path2::Line(a, b) = path else {
            self.bends.push((ink, path));
            return;
        };
        for run in Run::BOTH {
            let (one, two) = (run.other().of(a), run.other().of(b));
            if (one - two).abs() < TIE / 2.0 && (run.of(a) - run.of(b)).abs() > TIE {
                self.walls.push(Wall {
                    ink,
                    run,
                    at: f64::midpoint(one, two),
                    low: run.of(a).min(run.of(b)),
                    high: run.of(a).max(run.of(b)),
                });
                return;
            }
        }
        if a.to(b) > TIE {
            self.bends.push((ink, path));
        }
    }

    pub(super) fn squared(&mut self) -> bool {
        let bends = std::mem::take(&mut self.bends);
        for (ink, path) in bends {
            let Some((corner, [a, b])) = legs(&path) else {
                self.bends.push((ink, path));
                continue;
            };
            self.corners.push(corner);
            self.take(ink, a);
            self.take(ink, b);
        }
        self.bends.is_empty()
    }

    pub(super) fn marks(&self, run: Run) -> Vec<f64> {
        let mut out = Vec::new();
        for wall in &self.walls {
            if wall.run == run {
                out.extend([wall.low, wall.high]);
            } else {
                out.push(wall.at);
            }
        }
        for (_, path) in &self.bends {
            out.extend([run.of(path.at(0.0)), run.of(path.at(1.0))]);
        }
        out
    }

    pub(super) fn ink(&self, run: Run, along: f64, across: f64) -> Option<Ink> {
        let mut found = None;
        for wall in &self.walls {
            if wall.run == run
                && (wall.at - across).abs() < TIE
                && along > wall.low - TIE / 4.0
                && along < wall.high + TIE / 4.0
            {
                if wall.ink == Ink::Outline {
                    return Some(Ink::Outline);
                }
                found = Some(wall.ink);
            }
        }
        found
    }

    pub(super) fn foggy(&self, p: P2) -> bool {
        let gap = 4.0 * TIE;
        self.fog.iter().filter_map(area).any(|own| {
            p.x > own.low.x - gap
                && p.x < own.high.x + gap
                && p.y > own.low.y - gap
                && p.y < own.high.y + gap
        })
    }
}

pub(super) fn crossing(path: &Path2, run: Run, level: f64) -> Option<f64> {
    let (a, b) = (path.at(0.0), path.at(1.0));
    let (from, to) = (run.of(a), run.of(b));
    if level < from.min(to) - 1e-9 || level > from.max(to) + 1e-9 {
        return None;
    }
    match path {
        Path2::Line(..) => Some(((level - from) / (to - from)).clamp(0.0, 1.0)),
        Path2::Arc {
            center,
            radius,
            from: start,
            sweep,
        } => {
            let off = ((level - run.of(*center)) / radius).clamp(-1.0, 1.0);
            let base = match run {
                Run::First => off.acos(),
                Run::Second => off.asin(),
            };
            let twin = match run {
                Run::First => -base,
                Run::Second => TAU / 2.0 - base,
            };
            [base, twin]
                .into_iter()
                .map(|angle| {
                    let middle = sweep.mul_add(0.5, *start);
                    let by = (angle - middle + TAU / 2.0).rem_euclid(TAU) - TAU / 2.0;
                    by / sweep + 0.5
                })
                .min_by(|a, b| (a - 0.5).abs().total_cmp(&(b - 0.5).abs()))
                .map(|t| t.clamp(0.0, 1.0))
        }
        _ => None,
    }
}

pub(super) fn arced(center: P2, r: f64, from: P2, to: P2) -> Path2 {
    let angle = |p: P2| (p.y - center.y).atan2(p.x - center.x);
    let start = angle(from);
    let sweep = (angle(to) - start + TAU / 2.0).rem_euclid(TAU) - TAU / 2.0;
    arc(center, r, start, sweep)
}
