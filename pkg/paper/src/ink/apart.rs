use std::collections::BTreeMap;
use std::f64::consts::PI;
use std::sync::Arc;

use crate::ink::flat::{Ink, P2, Path2, Stroke, bounds};

pub(crate) const APART: f64 = 0.7;
pub(crate) const BESIDE: f64 = APART + 0.2;
const SAME: f64 = 0.05;
const TURNS: f64 = 180.0;
const SHARE: f64 = 0.25;

type Owner = Option<Arc<str>>;

#[derive(Clone, Copy)]
struct Run {
    index: usize,
    way: P2,
    off: f64,
    low: f64,
    high: f64,
}

impl Run {
    fn of(index: usize, path: &Path2) -> Option<(i64, Self)> {
        let Path2::Line(a, b) = path else {
            return None;
        };
        if a.to(*b) < APART {
            return None;
        }
        let way = a.way(*b);
        let turn = way.y.atan2(way.x).rem_euclid(PI);
        let step = (turn / PI * TURNS).round().rem_euclid(TURNS);
        let base = P2::default().polar(1.0, step / TURNS * PI);
        let way = if way.dot(base) < 0.0 {
            P2::new(-way.x, -way.y)
        } else {
            way
        };
        let (from, to) = (a.dot(way), b.dot(way));
        #[expect(clippy::cast_possible_truncation, reason = "a whole number below 180")]
        let key = step as i64;
        Some((
            key,
            Self {
                index,
                way,
                off: a.mix(*b, 0.5).dot(way.left()),
                low: from.min(to),
                high: from.max(to),
            },
        ))
    }

    fn shared(&self, other: &Self) -> f64 {
        self.high.min(other.high) - self.low.max(other.low)
    }

    fn line(&self, low: f64, high: f64) -> Path2 {
        let at = |x: f64| {
            P2::default()
                .along(self.way, x)
                .along(self.way.left(), self.off)
        };
        Path2::Line(at(low), at(high))
    }
}

fn doubled(runs: &[Run], middle: P2) -> Vec<(usize, Vec<Path2>)> {
    let mut out = Vec::new();
    for run in runs {
        let normal = run.way.left();
        let far = (run.off - middle.dot(normal)).abs();
        let mut left = vec![(run.low, run.high)];
        for other in runs {
            let gap = (other.off - run.off).abs();
            let outer = (other.off - middle.dot(normal)).abs() > far + SAME / 2.0;
            let stepped = other.low < run.low - gap / 2.0 && other.high > run.high + gap / 2.0;
            if gap < SAME || gap >= APART || !outer || stepped || run.shared(other) < 3.0 * APART {
                continue;
            }
            left = left
                .into_iter()
                .flat_map(|(low, high)| [(low, high.min(other.low)), (low.max(other.high), high)])
                .filter(|(low, high)| high - low > APART)
                .collect();
        }
        let whole = left.iter().map(|(low, high)| high - low).sum::<f64>();
        if whole < run.high - run.low - 1e-9 {
            let kept = left
                .iter()
                .map(|(low, high)| run.line(*low, *high))
                .collect();
            out.push((run.index, kept));
        }
    }
    out
}

fn beside(thin: &Run, thick: &[Run]) -> Option<f64> {
    let held = |own: &&Run| own.shared(thin) > (thin.high - thin.low) / 2.0;
    let near = thick
        .iter()
        .filter(held)
        .map(|own| thin.off - own.off)
        .filter(|gap| (SAME..BESIDE).contains(&gap.abs()))
        .min_by(|a, b| a.abs().total_cmp(&b.abs()))?;
    let edge = thin.off - near;
    let room = thick
        .iter()
        .filter(held)
        .map(|own| (own.off - edge) * near.signum())
        .filter(|far| *far > near.abs())
        .fold(f64::MAX, f64::min);
    let wanted = BESIDE.min(room * SHARE).max(near.abs());
    Some(edge + wanted.copysign(near))
}

fn ringed(center: P2, radius: f64, edges: &[(P2, f64)]) -> Option<f64> {
    let near = edges
        .iter()
        .filter(|(at, _)| at.to(center) < SAME)
        .map(|(_, edge)| radius - edge)
        .filter(|gap| (SAME..BESIDE).contains(&gap.abs()))
        .min_by(|a, b| a.abs().total_cmp(&b.abs()))?;
    let edge = radius - near;
    let wanted = BESIDE.min(2.0 * edge * SHARE).max(near.abs());
    Some(edge + wanted.copysign(near))
}

fn runs<'a>(own: impl Iterator<Item = (usize, &'a Stroke)>, ink: Ink) -> BTreeMap<i64, Vec<Run>> {
    let mut out: BTreeMap<i64, Vec<Run>> = BTreeMap::new();
    for (index, stroke) in own.filter(|(_, stroke)| stroke.ink == ink) {
        if let Some((key, run)) = Run::of(index, &stroke.path) {
            out.entry(key).or_default().push(run);
        }
    }
    out
}

fn moved(strokes: &[Stroke]) -> Vec<(usize, Vec<Path2>)> {
    let thick = runs(strokes.iter().enumerate(), Ink::Outline);
    let mut out = Vec::new();
    for (key, thin) in &runs(strokes.iter().enumerate(), Ink::Thin) {
        let edges = thick.get(key).map_or(&[][..], Vec::as_slice);
        for run in thin {
            if let Some(off) = beside(run, edges) {
                let run = Run { off, ..*run };
                out.push((run.index, vec![run.line(run.low, run.high)]));
            }
        }
    }
    let rings: Vec<(P2, f64)> = strokes
        .iter()
        .filter_map(|stroke| match (stroke.ink, &stroke.path) {
            (Ink::Outline, Path2::Arc { center, radius, .. }) => Some((*center, *radius)),
            _ => None,
        })
        .collect();
    for (index, stroke) in strokes.iter().enumerate() {
        if let (
            Ink::Thin,
            Path2::Arc {
                center,
                radius,
                from,
                sweep,
            },
        ) = (stroke.ink, &stroke.path)
            && let Some(radius) = ringed(*center, *radius, &rings)
        {
            let path = Path2::Arc {
                center: *center,
                radius,
                from: *from,
                sweep: *sweep,
            };
            out.push((index, vec![path]));
        }
    }
    out
}

fn merged(strokes: &[Stroke], own: &[usize]) -> Vec<(usize, Vec<Path2>)> {
    let own = || {
        own.iter()
            .filter_map(|index| Some((*index, strokes.get(*index)?)))
    };
    let lines: Vec<Stroke> = own().map(|(_, stroke)| stroke.clone()).collect();
    let Some(area) = bounds(&lines) else {
        return Vec::new();
    };
    let middle = area.low.mix(area.high, 0.5);
    let mut out = Vec::new();
    for runs in runs(own(), Ink::Outline).values() {
        let normal = runs.first().map_or_else(P2::default, |run| run.way.left());
        let wide = (area.high.x - area.low.x)
            .mul_add(normal.x.abs(), (area.high.y - area.low.y) * normal.y.abs());
        if wide > 3.0 * APART {
            out.extend(doubled(runs, middle));
        }
    }
    out
}

pub(crate) fn spread(strokes: Vec<Stroke>, owners: &[Owner]) -> (Vec<Stroke>, Vec<Owner>) {
    let mut parts: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (index, owner) in owners.iter().enumerate() {
        if let Some(owner) = owner {
            parts.entry(owner).or_default().push(index);
        }
    }
    let mut fresh: BTreeMap<usize, Vec<Path2>> = moved(&strokes).into_iter().collect();
    for own in parts.values() {
        fresh.extend(merged(&strokes, own));
    }
    let mut out = Vec::with_capacity(strokes.len());
    let mut whose = Vec::with_capacity(strokes.len());
    for (index, stroke) in strokes.into_iter().enumerate() {
        let owner = owners.get(index).cloned().flatten();
        let ink = stroke.ink;
        for path in fresh.remove(&index).unwrap_or_else(|| vec![stroke.path]) {
            out.push(Stroke { ink, path });
            whose.push(owner.clone());
        }
    }
    (out, whose)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kept(ends: [(f64, f64); 2]) -> Vec<Stroke> {
        let line = |a: (f64, f64), b: (f64, f64)| Stroke {
            ink: Ink::Outline,
            path: Path2::Line(P2::new(a.0, a.1), P2::new(b.0, b.1)),
        };
        let strokes = vec![
            line((0.0, 0.0), (13.0, 0.0)),
            line((ends[0].0, 0.6), (ends[1].0, 0.6)),
            line((0.0, 0.6), (0.0, 5.0)),
        ];
        let owners: Vec<Owner> = vec![Some(Arc::from("part")); 3];
        spread(strokes, &owners).0
    }

    fn length_at(strokes: &[Stroke], y: f64) -> f64 {
        strokes
            .iter()
            .filter_map(|s| match s.path {
                Path2::Line(a, b) if (a.y - y).abs() < 1e-6 && (b.y - y).abs() < 1e-6 => Some(a.to(b)),
                _ => None,
            })
            .sum()
    }

    #[test]
    fn a_shorter_line_between_two_slanted_ends_stays() {
        let out = kept([(0.65, 0.0), (12.35, 0.0)]);
        assert!((length_at(&out, 0.6) - 11.7).abs() < 1e-6);
    }

    #[test]
    fn a_line_as_long_as_its_neighbour_is_a_double() {
        let out = kept([(0.0, 0.0), (13.0, 0.0)]);
        assert!(length_at(&out, 0.6) < 1e-6);
    }
}
