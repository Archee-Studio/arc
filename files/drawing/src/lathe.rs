use arc_cad::{P2, Path2};

use crate::ink::arc;
use crate::ring::{NEAR, Ring};

#[derive(Clone, Debug)]
pub(crate) struct Span {
    pub(crate) a: P2,
    pub(crate) b: P2,
    pub(crate) path: Path2,
    index: usize,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Trim {
    pub(crate) name: &'static str,
    pub(crate) size: f64,
    pub(crate) angle: Option<f64>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Step {
    pub(crate) from: f64,
    pub(crate) to: f64,
    pub(crate) d: f64,
    pub(crate) end: Option<f64>,
    pub(crate) trims: Vec<Trim>,
}

pub(crate) type Here = (f64, usize, f64);
pub(crate) type Pick<'p> = &'p dyn Fn(f64, &[Here]) -> Option<(usize, f64)>;

fn heights(path: &Path2, x: f64) -> Vec<(f64, f64)> {
    match path {
        Path2::Line(a, b) if (a.x - b.x).abs() > NEAR => {
            let t = (x - a.x) / (b.x - a.x);
            if (0.0..=1.0).contains(&t) {
                vec![((b.y - a.y).mul_add(t, a.y), 0.0)]
            } else {
                Vec::new()
            }
        }
        Path2::Arc { center, radius, .. } if (x - center.x).abs() < *radius => {
            let high = radius.mul_add(*radius, -((x - center.x).powi(2))).sqrt();
            [1.0, -1.0]
                .into_iter()
                .map(|side: f64| (side.mul_add(high, center.y), side))
                .filter(|(y, _)| crate::ring::far(path, P2::new(x, *y)) < 1e-6)
                .collect()
        }
        _ => Vec::new(),
    }
}

fn part(path: &Path2, side: f64, from: f64, to: f64) -> Span {
    let at = |x: f64| match path {
        Path2::Arc { center, radius, .. } => {
            let off = (x - center.x).clamp(-radius, *radius);
            let high = radius.mul_add(*radius, -(off * off)).max(0.0).sqrt();
            P2::new(x, side.mul_add(high, center.y))
        }
        Path2::Line(a, b) => a.mix(*b, (x - a.x) / (b.x - a.x)),
        other => other.at(0.0),
    };
    let (a, b) = (at(from), at(to));
    let path = match path {
        Path2::Arc { center, radius, .. } => {
            let turn = |p: P2| (p.y - center.y).atan2(p.x - center.x);
            let sweep = (turn(b) - turn(a)).rem_euclid(std::f64::consts::TAU);
            let sweep = if sweep > std::f64::consts::PI {
                sweep - std::f64::consts::TAU
            } else {
                sweep
            };
            arc(*center, *radius, turn(a), sweep)
        }
        _ => Path2::Line(a, b),
    };
    Span {
        a,
        b,
        path,
        index: 0,
    }
}

pub(crate) fn stops(paths: &[Path2]) -> Vec<f64> {
    let mut out: Vec<f64> = paths
        .iter()
        .flat_map(|path| {
            let ends = [path.at(0.0).x, path.at(1.0).x];
            let turns = crate::ring::area(path).map(|area| [area.low.x, area.high.x]);
            ends.into_iter().chain(turns.into_iter().flatten())
        })
        .collect();
    out.sort_by(f64::total_cmp);
    out.dedup_by(|a, b| (*a - *b).abs() < NEAR);
    out
}

pub(crate) fn envelope(paths: &[Path2], pick: Pick<'_>) -> Vec<Span> {
    let stops = stops(paths);
    let mut out: Vec<Span> = Vec::new();
    for (from, to) in stops.iter().zip(stops.iter().skip(1)) {
        let x = f64::midpoint(*from, *to);
        let here: Vec<(f64, usize, f64)> = paths
            .iter()
            .enumerate()
            .flat_map(|(index, path)| {
                heights(path, x)
                    .into_iter()
                    .map(move |(y, side)| (y, index, side))
            })
            .collect();
        let Some((index, side)) = pick(x, &here) else {
            continue;
        };
        let Some(path) = paths.get(index) else {
            continue;
        };
        let mut made = part(path, side, *from, *to);
        made.index = index;
        let joined = out.last().is_some_and(|last| {
            let level = |span: &Span| (span.a.y - span.b.y).abs() < NEAR / 2.0;
            (last.b.x - made.a.x).abs() < NEAR
                && ((last.index == index && last.b.to(made.a) < NEAR)
                    || (level(last) && level(&made) && (last.b.y - made.a.y).abs() < NEAR / 2.0))
        });
        if joined && let Some(last) = out.pop() {
            let path = match (&last.path, &made.path) {
                (
                    Path2::Arc {
                        center,
                        radius,
                        from,
                        sweep,
                    },
                    Path2::Arc { sweep: more, .. },
                ) => arc(*center, *radius, *from, sweep + more),
                _ => Path2::Line(last.a, made.b),
            };
            made = Span {
                a: last.a,
                b: made.b,
                path,
                index: last.index,
            };
        }
        out.push(made);
    }
    out
}

fn slant(wide: f64, high: f64, d: f64) -> Option<f64> {
    let angle = (high.abs() / wide).atan().to_degrees();
    let tidy = (angle / 5.0).round() * 5.0;
    let off = (tidy.to_radians().tan() * wide - high.abs()).abs();
    (off < NEAR && (10.0..=75.0).contains(&tidy) && 4.0 * wide < d).then_some(tidy)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Wall {
    Outer,
    Bore,
}

pub(crate) fn steps(spans: &[Span], wall: Wall) -> Option<Vec<Step>> {
    let hollow = wall == Wall::Bore;
    let flat = |span: &Span| (span.a.y - span.b.y).abs() < NEAR / 2.0;
    let mut out: Vec<Step> = Vec::new();
    let mut waiting: Option<(Trim, f64)> = None;
    for (index, span) in spans.iter().enumerate() {
        let before = index.checked_sub(1).and_then(|index| spans.get(index));
        let after = spans.get(index + 1);
        let lies = |other: Option<&Span>, p: P2| {
            other.is_some_and(|other| flat(other) && (other.a.to(p) < NEAR || other.b.to(p) < NEAR))
        };
        if flat(span) {
            let mut step = Step {
                from: span.a.x,
                to: span.b.x,
                d: 2.0 * span.a.y,
                ..Step::default()
            };
            if let Some((trim, from)) = waiting.take() {
                step.from = from;
                step.trims.push(trim);
            }
            out.push(step);
            continue;
        }
        let (wide, high) = (span.b.x - span.a.x, span.b.y - span.a.y);
        let square = (wide - high.abs()).abs() < NEAR;
        let rising = high > 0.0;
        let ahead = after.is_some() && lies(after, span.b);
        let behind = lies(before, span.a) && out.last().is_some_and(|last| last.end.is_none());
        let own = if rising == hollow { before } else { after };
        let small = own.is_some_and(|own| 4.0 * wide < 2.0 * own.a.y);
        let angle = own.and_then(|own| slant(wide, high, 2.0 * own.a.y));
        let angle = angle.filter(|_| !square);
        let cut = square && (small || !hollow) || angle.is_some();
        let name = match &span.path {
            Path2::Line(..) if cut => Some(if rising != hollow {
                ("start_chamfer", true)
            } else {
                ("end_chamfer", false)
            }),
            Path2::Arc { center, .. } if square => {
                let under = center.y < span.a.y.max(span.b.y) - NEAR;
                Some(match (rising, under) {
                    (true, true) => ("start_round", true),
                    (true, false) => ("end_fillet", false),
                    (false, true) => ("end_round", false),
                    (false, false) => ("start_fillet", true),
                })
            }
            Path2::Arc { .. } => return None,
            _ => None,
        };
        match name {
            Some((name, true)) if ahead && waiting.is_none() => {
                let size = wide;
                waiting = Some((Trim { name, size, angle }, span.a.x));
            }
            Some((name, false)) if behind => {
                if let Some(last) = out.last_mut() {
                    last.to = span.b.x;
                    let size = wide;
                    last.trims.push(Trim { name, size, angle });
                }
            }
            _ if matches!(span.path, Path2::Line(..)) => out.push(Step {
                from: span.a.x,
                to: span.b.x,
                d: 2.0 * span.a.y,
                end: Some(2.0 * span.b.y),
                trims: Vec::new(),
            }),
            _ => return None,
        }
    }
    Some(out)
}

pub(crate) fn ring(outer: &[Span], bore: &[Span]) -> Option<Ring> {
    let (first, last) = (outer.first()?, outer.last()?);
    let mut under: Vec<Path2> = Vec::new();
    let mut at = P2::new(first.a.x, 0.0);
    let go = |to: P2, under: &mut Vec<Path2>, at: &mut P2| {
        if at.to(to) > NEAR {
            under.push(Path2::Line(*at, to));
        }
        *at = to;
    };
    if let Some(hole) = bore.first().filter(|hole| hole.a.x < first.a.x + NEAR) {
        at = P2::new(first.a.x, hole.a.y);
    }
    for hole in bore {
        if at.x < hole.a.x - NEAR {
            go(P2::new(at.x, 0.0), &mut under, &mut at);
            go(P2::new(hole.a.x, 0.0), &mut under, &mut at);
        }
        go(hole.a, &mut under, &mut at);
        under.push(hole.path.clone());
        at = hole.b;
    }
    if at.x < last.b.x - NEAR {
        go(P2::new(at.x, 0.0), &mut under, &mut at);
        go(P2::new(last.b.x, 0.0), &mut under, &mut at);
    }
    for span in outer.iter().rev() {
        go(span.b, &mut under, &mut at);
        under.push(crate::ring::back(&span.path));
        at = span.a;
    }
    if let Some(start) = under.first().map(|path| path.at(0.0)) {
        go(start, &mut under, &mut at);
    }
    Some(Ring {
        paths: crate::ring::fused(under),
        plain: true,
    })
}
