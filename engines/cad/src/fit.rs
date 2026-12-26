use std::f64::consts::{PI, TAU};

use crate::flat::{P2, Path2, Stroke, bow, bows};

const EXACT: f64 = 1e-4;
const CLOSE: f64 = 1e-3;
const CORNER: f64 = 0.35;

type Row = [f64; 6];

fn solve(mut rows: Vec<Row>) -> Option<Vec<f64>> {
    let get = |rows: &[Row], row: usize, column: usize| {
        rows.get(row)
            .and_then(|row| row.get(column))
            .copied()
            .unwrap_or(0.0)
    };
    let count = rows.len();
    for column in 0..count {
        let best = (column..count).max_by(|a, b| {
            get(&rows, *a, column)
                .abs()
                .total_cmp(&get(&rows, *b, column).abs())
        })?;
        rows.swap(column, best);
        let pivot = get(&rows, column, column);
        if pivot.abs() < 1e-14 {
            return None;
        }
        let lead = *rows.get(column)?;
        for (index, row) in rows.iter_mut().enumerate() {
            if index != column {
                let factor = row.get(column).copied().unwrap_or(0.0) / pivot;
                for (value, above) in row.iter_mut().zip(lead) {
                    *value = factor.mul_add(-above, *value);
                }
            }
        }
    }
    (0..count)
        .map(|index| Some(get(&rows, index, 5) / get(&rows, index, index)))
        .collect()
}

fn turns(angles: impl Iterator<Item = f64>) -> Option<(f64, f64)> {
    let mut first = None;
    let (mut before, mut sweep) = (0.0, 0.0);
    for angle in angles {
        if first.is_some() {
            sweep += (angle - before + PI).rem_euclid(TAU) - PI;
        } else {
            first = Some(angle);
        }
        before = angle;
    }
    let full = if (f64::abs(sweep) - TAU).abs() < 1e-6 {
        TAU.copysign(sweep)
    } else {
        sweep
    };
    first.map(|first| (first, full))
}

fn ellipse(points: &[P2]) -> Option<Path2> {
    if points.len() < 8 {
        return None;
    }
    let count = points.iter().fold(0.0, |count, _| count + 1.0);
    let sum = points
        .iter()
        .fold(P2::default(), |sum, p| sum.shift(p.x, p.y));
    let middle = P2::new(sum.x / count, sum.y / count);
    let size = points.iter().map(|p| middle.to(*p)).fold(0.0, f64::max);
    let mut rows = vec![[0.0; 6]; 5];
    for p in points {
        let (x, y) = ((p.x - middle.x) / size, (p.y - middle.y) / size);
        let terms = [x * x, x * y, y * y, x, y, 1.0];
        for (row, left) in rows.iter_mut().zip(terms) {
            for (value, right) in row.iter_mut().zip(terms) {
                *value = left.mul_add(right, *value);
            }
        }
    }
    let found = solve(rows)?;
    let &[a, b, c, d, e] = found.as_slice() else {
        return None;
    };
    let det = 4.0_f64.mul_add(a * c, -(b * b));
    if det <= 1e-9 {
        return None;
    }
    let spot = P2::new(
        b.mul_add(e, -2.0 * c * d) / det,
        b.mul_add(d, -2.0 * a * e) / det,
    );
    let level = 0.5_f64.mul_add(-d.mul_add(spot.x, e * spot.y), 1.0);
    let (half, spread) = (f64::midpoint(a, c), f64::hypot(a - c, b) / 2.0);
    let long = (level / (half - spread)).sqrt() * size;
    let short = (level / (half + spread)).sqrt() * size;
    if !long.is_finite() || !short.is_finite() || short < 1e-4 * long {
        return None;
    }
    let turn = 0.5_f64.mul_add(b.atan2(a - c), PI / 2.0);
    let center = P2::new(
        spot.x.mul_add(size, middle.x),
        spot.y.mul_add(size, middle.y),
    );
    let way = P2::new(turn.cos(), turn.sin());
    let angles = points.iter().map(|p| {
        let off = P2::new(p.x - center.x, p.y - center.y);
        (off.dot(way.left()) / short).atan2(off.dot(way) / long)
    });
    let (from, sweep) = turns(angles.clone())?;
    let ratio = short / long;
    let path = if ratio > 1.0 - 1e-7 {
        Path2::Arc {
            center,
            radius: long,
            from: from + turn,
            sweep,
        }
    } else {
        Path2::Ellipse {
            center,
            major: P2::new(way.x * long, way.y * long),
            ratio,
            from,
            sweep,
        }
    };
    let fits = points.iter().zip(angles).all(|(p, angle)| {
        let on = center
            .along(way, long * angle.cos())
            .along(way.left(), short * angle.sin());
        on.to(*p) < EXACT
    });
    (fits && sweep.abs() <= TAU + 1e-6 && path.at(1.0).to(*points.last()?) < EXACT).then_some(path)
}

fn lean(way: P2, to: P2) -> f64 {
    way.left().dot(to).atan2(way.dot(to))
}

fn mirrored(way: P2, chord: P2) -> P2 {
    let twice = 2.0 * way.dot(chord);
    P2::new(
        twice.mul_add(chord.x, -way.x),
        twice.mul_add(chord.y, -way.y),
    )
}

fn ways(points: &[P2]) -> Vec<P2> {
    let through = |a: P2, p: P2, b: P2| {
        let (near, far) = (a.to(p), p.to(b));
        let sum = P2::default().along(a.way(p), far).along(p.way(b), near);
        P2::default().way(sum)
    };
    let inner: Vec<P2> = points
        .windows(3)
        .filter_map(|three| match *three {
            [a, p, b] => Some(through(a, p, b)),
            _ => None,
        })
        .collect();
    let (Some(&first), Some(&last)) = (points.first(), points.last()) else {
        return Vec::new();
    };
    let second = points.get(1).copied().unwrap_or(last);
    let before = points.iter().rev().nth(1).copied().unwrap_or(first);
    let seam = lean(before.way(last), first.way(second)).abs();
    let (start, end) = if first.to(last) < 1e-6 && seam < CORNER {
        let way = through(before, first, second);
        (way, way)
    } else {
        let ahead = inner.first().copied().unwrap_or_else(|| first.way(last));
        let behind = inner.last().copied().unwrap_or_else(|| first.way(last));
        (
            mirrored(ahead, first.way(second)),
            mirrored(behind, before.way(last)),
        )
    };
    let mut out = vec![start];
    out.extend(inner);
    out.push(end);
    out
}

fn biarc((a, from): (P2, P2), (b, to): (P2, P2)) -> Vec<(P2, f64)> {
    let chord = a.way(b);
    let (start, end) = (lean(from, chord), lean(chord, to));
    if (start - end).abs() < 1e-7 {
        return vec![(a, (start / 2.0).tan())];
    }
    let span = P2::new(b.x - a.x, b.y - a.y);
    let sum = P2::new(from.x + to.x, from.y + to.y);
    let reach = span.dot(sum);
    let bend = 2.0 * (1.0 - from.dot(to));
    let size = if bend < 1e-12 {
        span.dot(span) / (2.0 * reach)
    } else {
        (bend.mul_add(span.dot(span), reach * reach).sqrt() - reach) / bend
    };
    let joint = P2::new(
        f64::midpoint(a.x, b.x) + size * (from.x - to.x) / 2.0,
        f64::midpoint(a.y, b.y) + size * (from.y - to.y) / 2.0,
    );
    let one = lean(from, a.way(joint));
    let two = lean(joint.way(b), to);
    vec![(a, (one / 2.0).tan()), (joint, (two / 2.0).tan())]
}

fn off(piece: &Path2, p: P2) -> f64 {
    match piece {
        Path2::Arc { center, radius, .. } => (center.to(p) - radius).abs(),
        Path2::Line(a, b) => P2::new(p.x - a.x, p.y - a.y).dot(a.way(*b).left()).abs(),
        _ => f64::INFINITY,
    }
}

fn smooth(points: &[P2]) -> Vec<(P2, f64)> {
    let ends: Vec<(P2, P2)> = points.iter().copied().zip(ways(points)).collect();
    let mut out = Vec::new();
    let mut start = 0;
    while let Some(&from) = ends.get(start) {
        let mut best = None;
        for (index, &to) in ends.iter().enumerate().skip(start + 1) {
            let pieces = biarc(from, to);
            let all: Vec<(P2, f64)> = pieces.iter().copied().chain([(to.0, 0.0)]).collect();
            let paths: Vec<Path2> = bows(&all).collect();
            let between = ends.iter().take(index).skip(start + 1);
            let fits = between
                .map(|(p, _)| {
                    paths
                        .iter()
                        .map(|path| off(path, *p))
                        .fold(f64::MAX, f64::min)
                })
                .all(|gap| gap < CLOSE);
            let calm = pieces.iter().all(|(_, bulge)| bulge.abs() < 0.9);
            if index > start + 1 && !(fits && calm) {
                break;
            }
            best = Some((index, pieces));
        }
        let Some((index, pieces)) = best else { break };
        out.extend(pieces);
        start = index;
    }
    out
}

pub(crate) fn bend(points: &[P2]) -> Vec<(P2, f64)> {
    let mut points = points.to_vec();
    points.dedup_by(|a, b| a.to(*b) < 1e-6);
    let Some(&last) = points.last() else {
        return Vec::new();
    };
    let mut cuts: Vec<usize> = points
        .windows(3)
        .enumerate()
        .filter_map(|(index, three)| match *three {
            [a, p, b] => (lean(a.way(p), p.way(b)).abs() > CORNER).then_some(index + 1),
            _ => None,
        })
        .collect();
    cuts.push(points.len().saturating_sub(1));
    let mut out = Vec::new();
    let mut start = 0;
    for end in cuts {
        if let Some(run) = points.get(start..=end) {
            out.extend(smooth(run));
        }
        start = end;
    }
    out.push((last, 0.0));
    out
}

fn exact(path: &Path2) -> Path2 {
    let Path2::Poly(points) = path else {
        return path.clone();
    };
    if let Some(path) = ellipse(points) {
        return path;
    }
    let found = bend(points);
    match *found.as_slice() {
        [(a, bulge), (b, _)] => bow(a, b, bulge),
        _ => Path2::Bend(found),
    }
}

pub(crate) fn settle(strokes: &mut [Stroke]) {
    for stroke in strokes {
        stroke.path = exact(&stroke.path);
    }
}

#[cfg(test)]
#[path = "fit.test.rs"]
mod tests;
