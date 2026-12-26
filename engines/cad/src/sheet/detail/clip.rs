use std::f64::consts::TAU;

use arc_design::Value;

use crate::flat::{Ink, P2, Path2, Stroke, bows};
use crate::section::Loop;

const FINE: u32 = 240;
const FACETS: u32 = 96;
const BEND: u32 = 12;

fn part(path: &Path2, from: f64, to: f64) -> Path2 {
    let at = |index: u32| path.at((to - from).mul_add(f64::from(index) / f64::from(FACETS), from));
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
        _ => Path2::Poly((0..=FACETS).map(at).collect()),
    }
}

pub(in crate::sheet) fn flowing(corners: &[P2]) -> Vec<P2> {
    let count = corners.len();
    if count == 0 {
        return Vec::new();
    }
    let at = |index: usize| corners.get(index % count).copied().unwrap_or_default();
    let bend = |index: usize| {
        let [a, b, c, d] = [0, 1, 2, 3].map(|step| at(index + step));
        (0..BEND).map(move |step| {
            let t = f64::from(step) / f64::from(BEND);
            let mix = |a: f64, b: f64, c: f64, d: f64| {
                let cubic = (3.0f64.mul_add(b - c, d) - a) * t;
                let square = 4.0f64.mul_add(c, 2.0f64.mul_add(a, -5.0 * b)) - d;
                0.5f64.mul_add(((cubic + square) * t + c - a) * t, b)
            };
            P2::new(mix(a.x, b.x, c.x, d.x), mix(a.y, b.y, c.y, d.y))
        })
    };
    (0..count).flat_map(bend).collect()
}

pub(crate) fn clipped(path: &Path2, held: &dyn Fn(P2) -> bool) -> Vec<Path2> {
    sifted(path, FINE, held)
}

pub(in crate::sheet) fn sifted(path: &Path2, fine: u32, held: &dyn Fn(P2) -> bool) -> Vec<Path2> {
    let inside = |t: f64| held(path.at(t));
    let turn = |mut low: f64, mut high: f64, state: bool| {
        for _ in 0..40 {
            let middle = f64::midpoint(low, high);
            if inside(middle) == state {
                low = middle;
            } else {
                high = middle;
            }
        }
        low
    };
    let stop = |index: u32| f64::from(index) / f64::from(fine);
    let mut out = Vec::new();
    let mut was = inside(0.0);
    let mut start = was.then_some(0.0);
    for index in 0..fine {
        let (a, b) = (stop(index), stop(index + 1));
        let now = inside(b);
        match (was, now) {
            (false, true) => start = Some(turn(a, b, false)),
            (true, false) => {
                if let Some(from) = start.take() {
                    let end = turn(a, b, true);
                    if end > from + 1e-9 {
                        out.push(part(path, from, end));
                    }
                }
            }
            _ => {}
        }
        was = now;
    }
    if let Some(from) = start
        && 1.0 > from + 1e-9
    {
        out.push(part(path, from, 1.0));
    }
    out
}

pub(in crate::sheet) fn round(center: P2, r: f64) -> Vec<P2> {
    (0..FACETS)
        .map(|i| center.polar(r, TAU * f64::from(i) / f64::from(FACETS)))
        .collect()
}

pub(in crate::sheet) fn face(ring: &Loop, edge: &[P2]) -> Loop {
    let mut closed = ring.clone();
    closed.extend(ring.first().copied());
    let mut points: Vec<P2> = bows(&closed)
        .flat_map(|bow| {
            let n = if matches!(bow, Path2::Line(..)) {
                1
            } else {
                48
            };
            (0..n).map(move |step| bow.at(f64::from(step) / f64::from(n)))
        })
        .collect();
    for (a, b) in edge.iter().zip(edge.iter().cycle().skip(1)) {
        let way = a.way(*b).left();
        let deep = |p: P2| P2::new(p.x - a.x, p.y - a.y).dot(way);
        let next: Vec<P2> = points
            .iter()
            .copied()
            .cycle()
            .skip(1)
            .take(points.len())
            .collect();
        let mut kept = Vec::new();
        for (p, q) in points.iter().copied().zip(next) {
            let (s, t) = (deep(p), deep(q));
            if s >= 0.0 {
                kept.push(p);
            }
            if (s >= 0.0) != (t >= 0.0) {
                kept.push(p.mix(q, s / (s - t)));
            }
        }
        points = kept;
    }
    points.into_iter().map(|p| (p, 0.0)).collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Boundary {
    Wave,
    Circle,
    None,
}

pub(super) fn boundary(value: &Value) -> Result<Boundary, String> {
    let Some(raw) = value.field("boundary") else {
        return Ok(Boundary::Wave);
    };
    match raw.text().map(|t| t.trim().to_ascii_lowercase()).as_deref() {
        Some("wave") => Ok(Boundary::Wave),
        Some("circle") => Ok(Boundary::Circle),
        Some("none") => Ok(Boundary::None),
        Some(other) => Err(format!("unknown detail boundary `{other}`")),
        None => Err("detail boundary must be wave, circle, or none".to_owned()),
    }
}

pub(super) fn clip_strokes(raw: &[Stroke], inside: &dyn Fn(P2) -> bool) -> Vec<Stroke> {
    let mut out = Vec::new();
    for s in raw.iter().filter(|s| s.ink != Ink::Hidden) {
        out.extend(
            clipped(&s.path, inside)
                .into_iter()
                .map(|path| Stroke { ink: s.ink, path }),
        );
    }
    out
}

pub(super) fn circle_stroke(ink: Ink, center: P2, radius: f64) -> Stroke {
    Stroke {
        ink,
        path: Path2::Arc {
            center,
            radius,
            from: 0.0,
            sweep: TAU,
        },
    }
}

pub(super) fn in_edge(p: P2, center: P2, r: f64, edge: Boundary) -> bool {
    match edge {
        Boundary::Wave => p.to(center) < wave_radius(r, (p.y - center.y).atan2(p.x - center.x)),
        Boundary::Circle | Boundary::None => p.to(center) < r,
    }
}

pub(super) fn clip_partial(raw: &[Stroke], center: P2, r: f64, edge: Boundary) -> Vec<Stroke> {
    let mut strokes = clip_strokes(raw, &|p| in_edge(p, center, r, edge));
    match edge {
        Boundary::Wave => {
            let pts = (0..=FACETS).map(|i| {
                let t = TAU * f64::from(i) / f64::from(FACETS);
                center.polar(wave_radius(r, t), t)
            });
            strokes.push(Stroke {
                ink: Ink::Thin,
                path: Path2::Poly(pts.collect()),
            });
        }
        Boundary::Circle => strokes.push(circle_stroke(Ink::Thin, center, r)),
        Boundary::None => {}
    }
    strokes
}

fn wave_radius(r: f64, turn: f64) -> f64 {
    r * (1.0 + 0.03 * (5.0 * turn + 0.4).sin() + 0.015 * (9.0 * turn).cos())
}

#[cfg(test)]
#[path = "clip.test.rs"]
mod tests;
