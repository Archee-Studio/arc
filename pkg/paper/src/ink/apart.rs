use std::collections::BTreeMap;
use std::f64::consts::PI;
use std::sync::Arc;

use crate::ink::flat::{Ink, P2, Path2, Stroke, bounds};
use crate::ink::merge::within;

pub(crate) const APART: f64 = 0.7;
pub(crate) const BESIDE: f64 = APART + 0.2;
const SAME: f64 = 0.05;
const TURNS: f64 = 180.0;
const SHARE: f64 = 0.25;
const TAIL: f64 = 8.0;
const LEVEL: f64 = 0.99;
const STEPS: u32 = 96;
const STUB: f64 = 8.0;
const MEETS: f64 = 0.3;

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

fn turned(own: &[(usize, &Stroke)]) -> Vec<(usize, Vec<Path2>)> {
    struct Ring {
        index: usize,
        center: P2,
        radius: f64,
        from: f64,
        sweep: f64,
    }
    let rings: Vec<Ring> = own
        .iter()
        .filter_map(|(index, stroke)| match (stroke.ink, &stroke.path) {
            (
                Ink::Outline,
                Path2::Arc {
                    center,
                    radius,
                    from,
                    sweep,
                },
            ) => Some(Ring {
                index: *index,
                center: *center,
                radius: *radius,
                from: from.min(from + sweep),
                sweep: sweep.abs(),
            }),
            _ => None,
        })
        .collect();
    let near = |a: &Ring, b: &Ring| {
        a.center.to(b.center) < SAME && (SAME..APART).contains(&(a.radius - b.radius).abs())
    };
    let most = |ring: &Ring| {
        let same = rings.iter().filter(|other| other.center.to(ring.center) < SAME);
        same.map(|other| other.radius).fold(0.0, f64::max)
    };
    let hides = |over: &Ring, under: &Ring| {
        let outer = over.radius > under.radius;
        near(over, under) && outer == (over.radius.max(under.radius) > most(under) - SAME)
    };
    let covered = |under: &Ring| {
        let steps: Vec<f64> = (0..=24_u32)
            .map(|step| under.sweep.mul_add(f64::from(step) / 24.0, under.from))
            .collect();
        let seen = steps.iter().filter(|angle| {
            rings.iter().filter(|over| hides(over, under)).any(|over| {
                (*angle - over.from).rem_euclid(2.0 * PI) <= over.sweep + 1e-6
            })
        });
        10 * seen.count() >= 9 * steps.len()
    };
    let lost = rings
        .iter()
        .filter(|ring| ring.radius > 3.0 * APART && covered(ring));
    lost.map(|ring| (ring.index, Vec::new())).collect()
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
    let mut out = turned(&own().collect::<Vec<_>>());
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

fn tailed(strokes: &[Stroke], own: &[usize]) -> Vec<(usize, Vec<Path2>)> {
    let thick = || {
        let own = own.iter().filter_map(|index| Some((*index, strokes.get(*index)?)));
        own.filter(|(_, stroke)| stroke.ink == Ink::Outline)
    };
    let curves: Vec<&Path2> = thick()
        .map(|(_, stroke)| &stroke.path)
        .filter(|path| matches!(path, Path2::Arc { .. }))
        .collect();
    let end = |a: P2, b: P2, index: usize| {
        let way = a.way(b);
        let turned = |curve: &&Path2| {
            let on = |t: f64, past: f64| {
                let (start, next) = (curve.at(t), curve.at(past));
                let long = start.to(b);
                let level = (start.dot(way.left()) - b.dot(way.left())).abs() < SAME;
                let along = start.to(next) > SAME && start.way(next).dot(way) > LEVEL;
                let beside = (1..=STEPS).any(|step| {
                    curve.at(t + (past - t).signum() * f64::from(step) / f64::from(STEPS)).to(b) < APART
                });
                let ahead = (b.dot(way) - start.dot(way)) > SAME && start.dot(way) - a.dot(way) > SAME;
                (level && ahead && along && beside && long < TAIL).then_some(start)
            };
            on(0.0, 0.05).or_else(|| on(1.0, 0.95))
        };
        let found = curves.iter().find_map(turned)?;
        let met = |stroke: &Stroke| {
            let ends = [stroke.path.at(0.0), stroke.path.at(1.0)];
            ends.iter().any(|p| p.to(b) < SAME)
        };
        let others = strokes.iter().enumerate();
        let near: Vec<(usize, &Stroke)> = others
            .filter(|(other, stroke)| *other != index && met(stroke))
            .collect();
        let stub = |(_, stroke): &(usize, &Stroke)| {
            matches!(stroke.path, Path2::Line(p, q) if p.to(q) < APART)
        };
        near.iter().all(stub).then(|| {
            let stubs = near.iter().map(|(other, _)| (*other, Vec::new()));
            (found, stubs.collect::<Vec<_>>())
        })
    };
    thick()
        .filter_map(|(index, stroke)| {
            let Path2::Line(a, b) = stroke.path else {
                return None;
            };
            let (from, to) = (end(b, a, index), end(a, b, index));
            let mut out: Vec<(usize, Vec<Path2>)> = Vec::new();
            let mut ends = [a, b];
            for (own, found) in ends.iter_mut().zip([from, to]) {
                if let Some((at, stubs)) = found {
                    *own = at;
                    out.extend(stubs);
                }
            }
            let [from, to] = ends;
            let moved = from.to(a) + to.to(b) > SAME;
            moved.then(|| {
                out.push((index, vec![Path2::Line(from, to)]));
                out
            })
        })
        .flatten()
        .collect()
}

fn stubs(strokes: &[Stroke]) -> impl Iterator<Item = (usize, Vec<Path2>)> {
    let loose = |index: usize, end: P2| {
        let mut others = strokes.iter().enumerate().filter(|(other, _)| *other != index);
        !others.any(|(_, other)| within(&other.path, end, MEETS))
    };
    let brief = strokes
        .iter()
        .enumerate()
        .filter(|(_, stroke)| stroke.ink == Ink::Hidden && stroke.path.length() < STUB);
    let open = brief.filter(move |(index, stroke)| [0.0, 1.0].iter().any(|at| loose(*index, stroke.path.at(*at))));
    open.map(|(index, _)| (index, Vec::new()))
}

fn hidden_tailed(strokes: &[Stroke], own: &[usize]) -> Vec<(usize, Vec<Path2>)> {
    let curves: Vec<(usize, &Path2, f64)> = own
        .iter()
        .filter_map(|&index| {
            let stroke = strokes.get(index)?;
            if stroke.ink != Ink::Hidden {
                return None;
            }
            match &stroke.path {
                path @ Path2::Arc { radius, .. } => Some((index, path, *radius)),
                _ => None,
            }
        })
        .collect();
    if curves.is_empty() {
        return Vec::new();
    }
    let loose = |index: usize, skip: usize, end: P2| {
        !strokes
            .iter()
            .enumerate()
            .any(|(other, stroke)| other != index && other != skip && within(&stroke.path, end, MEETS))
    };
    let trim = |index: usize, a: P2, b: P2| {
        let way = a.way(b);
        let len = a.to(b);
        let mut best: Option<f64> = None;
        for (skip, curve, radius) in &curves {
            if !loose(index, *skip, b) {
                continue;
            }
            let cap = radius + SAME;
            for (t, past) in [(0.0, 0.05), (1.0, 0.95)] {
                let (start, next) = (curve.at(t), curve.at(past));
                let off = P2::new(start.x - a.x, start.y - a.y);
                let along = off.dot(way);
                let aside = off.dot(way.left()).abs();
                let tail = len - along;
                if aside >= SAME || along <= SAME || tail <= SAME || tail > cap {
                    continue;
                }
                let dir = start.way(next);
                if dir.dot(way) > LEVEL {
                    best = Some(best.map_or(along, |prev| prev.max(along)));
                }
            }
        }
        best.map(|along| a.along(way, along))
    };
    let mut out = Vec::new();
    for &index in own {
        let Some(Stroke {
            ink: Ink::Hidden,
            path: Path2::Line(a, b),
        }) = strokes.get(index)
        else {
            continue;
        };
        let from = trim(index, *b, *a).unwrap_or(*a);
        let to = trim(index, *a, *b).unwrap_or(*b);
        if from.to(*a) + to.to(*b) > SAME {
            let kept = if from.to(to) > SAME {
                vec![Path2::Line(from, to)]
            } else {
                Vec::new()
            };
            out.push((index, kept));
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
        let tails = tailed(&strokes, own);
        let htails = hidden_tailed(&strokes, own);
        fresh.extend(merged(&strokes, own));
        fresh.extend(tails);
        fresh.extend(htails);
    }
    fresh.extend(stubs(&strokes));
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
    fn the_circle_of_a_small_chamfer_is_left_out_beside_the_edge() {
        let ring = |radius: f64, sweep: f64| Stroke {
            ink: Ink::Outline,
            path: Path2::Arc {
                center: P2::default(),
                radius,
                from: 0.0,
                sweep,
            },
        };
        let left = |strokes: Vec<Stroke>| {
            let owners = vec![Some(Arc::from("wheel")); strokes.len()];
            spread(strokes, &owners).0.len()
        };
        let full = 2.0 * PI;
        assert_eq!(left(vec![ring(50.0, full), ring(49.5, full)]), 1);
        assert_eq!(left(vec![ring(50.0, full), ring(48.0, full)]), 2);
        assert_eq!(left(vec![ring(50.0, 1.0), ring(49.5, full)]), 2);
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

    #[test]
    fn a_line_that_runs_past_its_round_ends_where_the_round_begins() {
        let line = |a: (f64, f64), b: (f64, f64)| Stroke {
            ink: Ink::Outline,
            path: Path2::Line(P2::new(a.0, a.1), P2::new(b.0, b.1)),
        };
        let round = Stroke {
            ink: Ink::Outline,
            path: Path2::Arc {
                center: P2::new(0.0, -30.0),
                radius: 30.0,
                from: std::f64::consts::FRAC_PI_2,
                sweep: std::f64::consts::FRAC_PI_2,
            },
        };
        let strokes = vec![line((60.0, 0.0), (-5.0, 0.0)), line((-5.0, 0.0), (-5.0, -0.42)), round];
        let owners: Vec<Owner> = vec![Some(Arc::from("part")); 3];
        let out = spread(strokes, &owners).0;
        assert_eq!(out.len(), 2);
        assert!((length_at(&out, 0.0) - 60.0).abs() < 1e-6);
    }
    #[test]
    fn a_short_hidden_line_that_ends_in_the_open_is_left_out() {
        let line = |ink: Ink, ends: [(f64, f64); 2]| {
            let [a, b] = ends.map(|(x, y)| P2::new(x, y));
            Stroke { ink, path: Path2::Line(a, b) }
        };
        let foot = line(Ink::Outline, [(0.0, 0.0), (40.0, 0.0)]);
        let count = |high: f64| {
            let strokes = vec![foot.clone(), line(Ink::Hidden, [(10.0, 0.0), (10.0, high)])];
            spread(strokes, &[None, None]).0.len()
        };
        assert_eq!((count(6.0), count(30.0)), (1, 2));
        let roof = line(Ink::Outline, [(0.0, 6.0), (40.0, 6.0)]);
        let strokes = vec![foot.clone(), roof, line(Ink::Hidden, [(10.0, 0.0), (10.0, 6.0)])];
        assert_eq!(spread(strokes, &[None, None, None]).0.len(), 3);
    }

    #[test]
    fn a_hidden_line_past_a_hidden_arc_trims_to_the_arc_tangent() {
        let line = |a: (f64, f64), b: (f64, f64)| Stroke {
            ink: Ink::Hidden,
            path: Path2::Line(P2::new(a.0, a.1), P2::new(b.0, b.1)),
        };
        let corner = Stroke {
            ink: Ink::Hidden,
            path: Path2::Arc {
                center: P2::new(13.2, 13.2),
                radius: 13.2,
                from: -std::f64::consts::FRAC_PI_2,
                sweep: -std::f64::consts::FRAC_PI_2,
            },
        };
        let strokes = vec![
            line((100.0, 0.0), (0.0, 0.0)),
            line((0.0, 11.73), (0.0, 80.0)),
            line((10.0, 50.0), (55.0, 50.0)),
            corner.clone(),
        ];
        let owners = vec![Some(Arc::from("wall")); strokes.len()];
        let out = spread(strokes, &owners).0;
        let top = out.iter().find_map(|s| match s.path {
            Path2::Line(a, b) if a.y.abs() < 1e-6 && b.y.abs() < 1e-6 => Some((a.x, b.x)),
            _ => None,
        });
        assert_eq!(top.map(|(a, b)| (a.round(), b.round())), Some((100.0, 13.0)));
        let left = out.iter().find_map(|s| match s.path {
            Path2::Line(a, b) if a.x.abs() < 1e-6 && b.x.abs() < 1e-6 => Some((a.y, b.y)),
            _ => None,
        });
        assert_eq!(left.map(|(a, b)| (a.round(), b.round())), Some((13.0, 80.0)));
        let far = out.iter().find_map(|s| match s.path {
            Path2::Line(a, b) if (a.y - 50.0).abs() < 1e-6 => Some((a.x, b.x)),
            _ => None,
        });
        assert_eq!(far, Some((10.0, 55.0)));
        assert!(out.iter().all(|s| s.path.length() > SAME));
    }
}
