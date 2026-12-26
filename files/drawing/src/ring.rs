mod index;
mod net;

use std::f64::consts::TAU;

use arc_cad::{P2, Path2};

use self::index::PointBvh;
use self::net::Net;
use crate::write::{arrive, leave, turn};

pub(crate) const NEAR: f64 = 2e-3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Hand {
    Same,
    Mirror,
}

#[derive(Clone, Debug)]
pub(crate) struct Ring {
    pub(crate) paths: Vec<Path2>,
    pub(crate) plain: bool,
}

#[derive(Debug, Default)]
pub(crate) struct Shapes {
    pub(crate) rings: Vec<Ring>,
    pub(crate) loose: Vec<Path2>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Area {
    pub(crate) low: P2,
    pub(crate) high: P2,
}

impl Area {
    pub(crate) fn around(points: impl IntoIterator<Item = P2>) -> Option<Self> {
        points.into_iter().fold(None, |found: Option<Self>, p| {
            let own = Self { low: p, high: p };
            Some(found.map_or(own, |found| found.joined(own)))
        })
    }

    pub(crate) fn joined(self, other: Self) -> Self {
        Self {
            low: P2::new(self.low.x.min(other.low.x), self.low.y.min(other.low.y)),
            high: P2::new(self.high.x.max(other.high.x), self.high.y.max(other.high.y)),
        }
    }

    pub(crate) fn meets(self, other: Self, gap: f64) -> bool {
        self.low.x <= other.high.x + gap
            && other.low.x <= self.high.x + gap
            && self.low.y <= other.high.y + gap
            && other.low.y <= self.high.y + gap
    }

    pub(crate) fn holds(self, p: P2) -> bool {
        p.x >= self.low.x && p.x <= self.high.x && p.y >= self.low.y && p.y <= self.high.y
    }

    pub(crate) fn wide(self) -> f64 {
        self.high.x - self.low.x
    }

    pub(crate) fn high(self) -> f64 {
        self.high.y - self.low.y
    }

    pub(crate) fn middle(self) -> P2 {
        self.low.mix(self.high, 0.5)
    }
}

pub(crate) fn area(path: &Path2) -> Option<Area> {
    match path {
        Path2::Arc {
            center,
            radius,
            from,
            sweep,
        } => {
            let turns = (0..4).filter_map(|quarter| {
                let angle = f64::from(quarter) * TAU / 4.0;
                let past = if *sweep < 0.0 {
                    from - angle
                } else {
                    angle - from
                };
                (past.rem_euclid(TAU) <= sweep.abs()).then(|| center.polar(*radius, angle))
            });
            Area::around(turns.chain([path.at(0.0), path.at(1.0)]))
        }
        Path2::Line(a, b) => Area::around([*a, *b]),
        _ => Area::around((0..=64).map(|step| path.at(f64::from(step) / 64.0))),
    }
}

pub(crate) fn extent<'p>(paths: impl IntoIterator<Item = &'p Path2>) -> Option<Area> {
    paths.into_iter().filter_map(area).reduce(Area::joined)
}

pub(crate) fn far(path: &Path2, p: P2) -> f64 {
    match path {
        Path2::Line(a, b) => {
            let size = a.to(*b).max(1e-12);
            let along = P2::new(p.x - a.x, p.y - a.y).dot(a.way(*b)) / size;
            a.mix(*b, along.clamp(0.0, 1.0)).to(p)
        }
        Path2::Arc {
            center,
            radius,
            from,
            sweep,
        } => {
            let start = if *sweep < 0.0 { from + sweep } else { *from };
            let angle = (p.y - center.y).atan2(p.x - center.x);
            if (angle - start).rem_euclid(TAU) <= sweep.abs() {
                (center.to(p) - radius).abs()
            } else {
                path.at(0.0).to(p).min(path.at(1.0).to(p))
            }
        }
        _ => (0..256)
            .map(|step| {
                let at = |step: i32| path.at(f64::from(step) / 256.0);
                far(&Path2::Line(at(step), at(step + 1)), p)
            })
            .fold(f64::MAX, f64::min),
    }
}

pub(crate) fn back(path: &Path2) -> Path2 {
    match path {
        Path2::Line(a, b) => Path2::Line(*b, *a),
        Path2::Arc {
            center,
            radius,
            from,
            sweep,
        } => Path2::Arc {
            center: *center,
            radius: *radius,
            from: from + sweep,
            sweep: -sweep,
        },
        other => other.clone(),
    }
}

pub(crate) fn piece(path: &Path2, from: f64, to: f64) -> Path2 {
    match path {
        Path2::Line(a, b) => Path2::Line(a.mix(*b, from), a.mix(*b, to)),
        Path2::Arc {
            center,
            radius,
            from: start,
            sweep,
        } => Path2::Arc {
            center: *center,
            radius: *radius,
            from: sweep.mul_add(from, *start),
            sweep: sweep * (to - from),
        },
        other => other.clone(),
    }
}

pub(crate) fn along(path: &Path2, p: P2) -> Option<f64> {
    if far(path, p) > NEAR {
        return None;
    }
    match path {
        Path2::Line(a, b) => {
            let size = a.to(*b);
            Some(P2::new(p.x - a.x, p.y - a.y).dot(a.way(*b)) / size)
        }
        Path2::Arc {
            center,
            from,
            sweep,
            ..
        } => {
            let angle = (p.y - center.y).atan2(p.x - center.x);
            let past = if *sweep < 0.0 {
                from - angle
            } else {
                angle - from
            };
            Some(past.rem_euclid(TAU) / sweep.abs())
        }
        _ => None,
    }
}

impl Ring {
    pub(crate) fn turn(&self) -> f64 {
        self.paths
            .iter()
            .map(|path| {
                let steps = if matches!(path, Path2::Line(..)) {
                    1
                } else {
                    48
                };
                (0..steps)
                    .map(|step| {
                        let at = |step: i32| path.at(f64::from(step) / f64::from(steps));
                        let (a, b) = (at(step), at(step + 1));
                        a.x.mul_add(b.y, -(a.y * b.x)) / 2.0
                    })
                    .sum::<f64>()
            })
            .sum()
    }

    pub(crate) fn extent(&self) -> Option<Area> {
        extent(&self.paths)
    }

    pub(crate) fn bent(&self) -> bool {
        let mut paths = self.paths.iter();
        paths.any(|path| matches!(path, Path2::Arc { .. }))
    }

    pub(crate) fn disc(&self) -> Option<(P2, f64)> {
        let mut found = None;
        for path in &self.paths {
            let Path2::Arc { center, radius, .. } = path else {
                return None;
            };
            let (at, r) = *found.get_or_insert((*center, *radius));
            if at.to(*center) > NEAR || (r - radius).abs() > NEAR {
                return None;
            }
        }
        found
    }

    pub(crate) fn turned(&self) -> Self {
        Self {
            paths: self.paths.iter().rev().map(back).collect(),
            plain: self.plain,
        }
    }

    pub(crate) fn mapped(&self, go: &dyn Fn(P2) -> P2, hand: Hand) -> Self {
        let paths = self.paths.iter().map(|path| moved(path, go, hand));
        let made = Self {
            paths: paths.collect(),
            plain: self.plain,
        };
        if hand == Hand::Mirror {
            made.turned()
        } else {
            made
        }
    }
}

pub(crate) fn moved(path: &Path2, go: &dyn Fn(P2) -> P2, hand: Hand) -> Path2 {
    match path {
        Path2::Line(a, b) => Path2::Line(go(*a), go(*b)),
        Path2::Arc {
            center,
            radius,
            sweep,
            ..
        } => {
            let (middle, start) = (go(*center), go(path.at(0.0)));
            Path2::Arc {
                center: middle,
                radius: *radius,
                from: (start.y - middle.y).atan2(start.x - middle.x),
                sweep: if hand == Hand::Mirror { -sweep } else { *sweep },
            }
        }
        Path2::Ellipse {
            center,
            major,
            ratio,
            from,
            sweep,
        } => {
            let (middle, tip) = (go(*center), go(center.shift(major.x, major.y)));
            let sign = if hand == Hand::Mirror { -1.0 } else { 1.0 };
            Path2::Ellipse {
                center: middle,
                major: P2::new(tip.x - middle.x, tip.y - middle.y),
                ratio: *ratio,
                from: from * sign,
                sweep: sweep * sign,
            }
        }
        Path2::Bend(points) => Path2::Bend(
            points
                .iter()
                .map(|(p, bulge)| (go(*p), if hand == Hand::Mirror { -bulge } else { *bulge }))
                .collect(),
        ),
        Path2::Poly(points) => Path2::Poly(points.iter().map(|p| go(*p)).collect()),
    }
}

fn smooth(a: &Path2, b: &Path2) -> Option<Path2> {
    match (a, b) {
        (Path2::Line(p, q), Path2::Line(_, r)) => (far(&Path2::Line(*p, *r), *q) < NEAR / 2.0
            && p.way(*q).dot(q.way(*r)) > 0.0)
            .then_some(Path2::Line(*p, *r)),
        (
            Path2::Arc {
                center,
                radius,
                from,
                sweep,
            },
            Path2::Arc {
                center: other,
                radius: size,
                sweep: more,
                ..
            },
        ) => {
            let same = center.to(*other) < NEAR
                && (radius - size).abs() < NEAR
                && sweep * more > 0.0
                && (sweep + more).abs() < TAU + 1e-6;
            same.then(|| Path2::Arc {
                center: *center,
                radius: *radius,
                from: *from,
                sweep: sweep + more,
            })
        }
        _ => None,
    }
}

fn sliver(before: &Path2, path: &Path2, after: &Path2) -> bool {
    let bent = |path: &Path2| matches!(path, Path2::Arc { .. });
    let flat = |a: &Path2, b: &Path2| turn(arrive(a), leave(b)).abs() < 0.05;
    !bent(path)
        && path.length() < 0.2
        && bent(before)
        && bent(after)
        && flat(before, path)
        && flat(path, after)
}

pub(crate) fn fused(paths: Vec<Path2>) -> Vec<Path2> {
    let count = paths.len();
    let next = paths.iter().cycle().skip(1);
    let before = paths.iter().cycle().skip(count.saturating_sub(1));
    let paths: Vec<Path2> = paths
        .iter()
        .zip(before.zip(next))
        .filter(|(path, (before, after))| !sliver(before, path, after))
        .map(|(path, _)| path.clone())
        .collect();
    let mut out: Vec<Path2> = Vec::new();
    for path in paths {
        match out.last().and_then(|last| smooth(last, &path)) {
            Some(made) => {
                out.pop();
                out.push(made);
            }
            None => out.push(path),
        }
    }
    if out.len() > 2
        && let (Some(last), Some(first)) = (out.last(), out.first())
        && let Some(made) = smooth(last, first)
    {
        out.pop();
        if let Some(head) = out.first_mut() {
            *head = made;
        }
    }
    out
}

fn trimmed(walk: Vec<(usize, Path2)>) -> Vec<(usize, Path2)> {
    let mut stack: Vec<(usize, Path2)> = Vec::with_capacity(walk.len());
    for item in walk {
        if stack.last().is_some_and(|top| top.0 == item.0) {
            stack.pop();
        } else {
            stack.push(item);
        }
    }
    let mut lo = 0_usize;
    let mut hi = stack.len();
    while hi.saturating_sub(lo) > 1 {
        let first = stack.get(lo).map(|one| one.0);
        let last = stack.get(hi - 1).map(|one| one.0);
        if first.is_some() && first == last {
            lo += 1;
            hi -= 1;
        } else {
            break;
        }
    }
    stack.truncate(hi);
    if lo > 0 {
        stack.drain(0..lo);
    }
    stack
}

fn opened(paths: &[Path2]) -> Vec<Path2> {
    let mut has_closed_arc = false;
    let mut ends = Vec::new();
    for path in paths {
        if path.closed() {
            if matches!(path, Path2::Arc { .. }) {
                has_closed_arc = true;
            }
        } else {
            ends.push(path.at(0.0));
            ends.push(path.at(1.0));
        }
    }
    if !has_closed_arc || ends.is_empty() {
        return paths.to_vec();
    }
    let bvh = PointBvh::new(&ends);
    let mut stack = Vec::with_capacity(64);
    let mut out = Vec::with_capacity(paths.len());
    for path in paths {
        if let Path2::Arc { center, radius, .. } = path
            && path.closed()
            && let Some(p) = bvh.first_on_arc(path, *center, *radius, &mut stack)
        {
            let from = (p.y - center.y).atan2(p.x - center.x);
            out.push(crate::ink::arc(*center, *radius, from, TAU / 2.0));
            out.push(crate::ink::arc(
                *center,
                *radius,
                from + TAU / 2.0,
                TAU / 2.0,
            ));
        } else {
            out.push(path.clone());
        }
    }
    out
}

pub(crate) fn shapes(paths: &[Path2]) -> Shapes {
    let mut out = Shapes::default();
    let paths = &opened(paths);
    let (whole, parts): (Vec<&Path2>, Vec<&Path2>) = paths.iter().partition(|path| path.closed());
    for path in whole {
        match path {
            Path2::Arc { .. } => out.rings.push(Ring {
                paths: vec![path.clone()],
                plain: true,
            }),
            _ => out.loose.push(path.clone()),
        }
    }
    let (bent, parts): (Vec<&Path2>, Vec<&Path2>) = parts
        .into_iter()
        .partition(|path| !matches!(path, Path2::Line(..) | Path2::Arc { .. }));
    out.loose.extend(bent.into_iter().cloned());
    let parts: Vec<Path2> = parts.into_iter().cloned().collect();
    let net = Net::new(&parts);
    let mut used = vec![0_u32; net.edges.len()];
    let mut stamp = 1_u32;
    for group in net.lot() {
        let walk = net.outer(&group).map(trimmed).unwrap_or_default();
        for (index, _) in &walk {
            if let Some(u) = used.get_mut(*index) {
                *u = stamp;
            }
        }
        let mut plain = true;
        for index in &group {
            if used.get(*index).copied() != Some(stamp) {
                plain = false;
                if let Some((_, _, path)) = net.edges.get(*index) {
                    out.loose.push(path.clone());
                }
            }
        }
        stamp = stamp.wrapping_add(1).max(1);
        if walk.is_empty() {
            continue;
        }
        let ring = Ring {
            plain,
            paths: fused(walk.into_iter().map(|(_, path)| path).collect()),
        };
        let ring = if ring.turn() < 0.0 {
            ring.turned()
        } else {
            ring
        };
        out.rings.push(ring);
    }
    out
}
