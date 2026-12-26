use std::f64::consts::TAU;

use acadrust::entities::{BoundaryEdge, Hatch, HatchPatternLine, HatchStyleType};
use acadrust::types::Transform;
use arc_cad::{Mark, P2, Step};

use super::way::{Curve, Ends, Way, bent, flat, round, smooth, straight, sweep};
use super::{Look, Painter};

const MOST: usize = 150_000;

fn edge(edge: &BoundaryEdge) -> Vec<Step> {
    match edge {
        BoundaryEdge::Line(own) => straight(
            &[
                P2::new(own.start.x, own.start.y),
                P2::new(own.end.x, own.end.y),
            ],
            Ends::Open,
        ),
        BoundaryEdge::CircularArc(own) => {
            let turn = sweep(own.start_angle, own.end_angle);
            let sign = if own.counter_clockwise { 1.0 } else { -1.0 };
            let center = P2::new(own.center.x, own.center.y);
            round(center, own.radius, sign * own.start_angle, sign * turn)
        }
        BoundaryEdge::EllipticArc(own) => {
            let turn = sweep(own.start_angle, own.end_angle);
            let sign = if own.counter_clockwise { 1.0 } else { -1.0 };
            let (major, ratio) = (own.major_axis_endpoint, own.minor_axis_ratio);
            let way = Way([
                major.x,
                major.y,
                -major.y * ratio,
                major.x * ratio,
                own.center.x,
                own.center.y,
            ]);
            way.put(round(
                P2::default(),
                1.0,
                sign * own.start_angle,
                sign * turn,
            ))
        }
        BoundaryEdge::Spline(own) => {
            let weights: Vec<f64> = own.control_points.iter().map(|p| p.z).collect();
            let made = Curve {
                degree: usize::try_from(own.degree).unwrap_or(3),
                knots: &own.knots,
                points: own
                    .control_points
                    .iter()
                    .map(|p| P2::new(p.x, p.y))
                    .collect(),
                weights: if own.rational { &weights } else { &[] },
            };
            made.line().map_or_else(
                || {
                    let points: Vec<P2> =
                        own.fit_points.iter().map(|p| P2::new(p.x, p.y)).collect();
                    smooth(&points)
                },
                |line| straight(&line, Ends::Open),
            )
        }
        BoundaryEdge::Polyline(own) => {
            let count = own.vertices.len();
            let corners = own.vertices.iter().zip(own.vertices.iter().cycle().skip(1));
            let mut out: Vec<Step> = Vec::new();
            for (a, b) in corners.take(count) {
                let steps = bent(P2::new(a.x, a.y), P2::new(b.x, b.y), a.z);
                let skip = usize::from(!out.is_empty());
                out.extend(steps.into_iter().skip(skip));
            }
            out
        }
    }
}

pub(super) fn rings(hatch: &Hatch, size: f64) -> Vec<Vec<P2>> {
    let outer = hatch.style == HatchStyleType::Ignore
        && hatch.paths.iter().any(|path| path.flags.is_external());
    let paths = hatch
        .paths
        .iter()
        .filter(|path| !outer || path.flags.is_external());
    let ring = |edges: &[BoundaryEdge]| {
        let mut out: Vec<P2> = Vec::new();
        for (index, own) in edges.iter().enumerate() {
            let mut points = flat(&edge(own), size);
            let ends = points.first().zip(points.last());
            let turn = match (out.last(), ends) {
                (Some(last), Some((start, end))) => last.to(*end) < last.to(*start),
                _ => ends.is_some_and(|(start, end)| {
                    let next = edges.get(index + 1).map(|next| flat(&edge(next), size));
                    next.is_some_and(|next| {
                        let near = |p: &P2| {
                            let ends = [next.first(), next.last()];
                            let far = ends.into_iter().flatten().map(|q| p.to(*q));
                            far.fold(f64::MAX, f64::min)
                        };
                        near(start) < near(end)
                    })
                }),
            };
            if turn {
                points.reverse();
            }
            out.extend(points);
        }
        out
    };
    paths
        .map(|path| ring(&path.edges))
        .filter(|ring| ring.len() > 2)
        .collect()
}

struct Bars<'b> {
    line: &'b HatchPatternLine,
    phase: f64,
}

impl Bars<'_> {
    fn spans_into(
        active: &[(P2, P2)],
        level: f64,
        hits: &mut Vec<f64>,
        spans: &mut Vec<(f64, f64)>,
    ) {
        hits.clear();
        spans.clear();
        for (a, b) in active {
            let (s, t) = (a.y - level, b.y - level);
            if (s > 0.0) != (t > 0.0) {
                hits.push(a.mix(*b, s / (s - t)).x);
            }
        }
        let len = hits.len();
        if len <= 32 {
            for i in 1..len {
                let Some(&key) = hits.get(i) else {
                    break;
                };
                let mut j = i;
                while j > 0 {
                    let Some(&prev) = hits.get(j - 1) else {
                        break;
                    };
                    if prev.total_cmp(&key) == std::cmp::Ordering::Greater {
                        if let Some(slot) = hits.get_mut(j) {
                            *slot = prev;
                        }
                        j -= 1;
                    } else {
                        break;
                    }
                }
                if let Some(slot) = hits.get_mut(j) {
                    *slot = key;
                }
            }
        } else {
            hits.sort_unstable_by(f64::total_cmp);
        }
        let mut idx = 0_usize;
        while idx + 1 < len {
            if let (Some(&from), Some(&to)) = (hits.get(idx), hits.get(idx + 1))
                && to > from
            {
                spans.push((from, to));
            }
            idx += 2;
        }
    }

    fn dashes(&self, (from, to): (f64, f64), out: &mut Vec<(f64, f64)>) {
        let dashes = &self.line.dash_lengths;
        let whole: f64 = dashes.iter().map(|part| part.abs()).sum();
        if !whole.is_finite()
            || whole <= 0.0
            || !from.is_finite()
            || !to.is_finite()
            || !self.phase.is_finite()
            || (to - from) / whole > 5000.0
        {
            out.push((from, to));
            return;
        }
        let mut at = ((from - self.phase) / whole)
            .floor()
            .mul_add(whole, self.phase);
        if !at.is_finite() {
            out.push((from, to));
            return;
        }
        while at < to {
            let start_at = at;
            for part in dashes {
                let next = at + part.abs();
                let (a, b) = (at.max(from), next.min(to));
                if *part >= 0.0 && b >= a {
                    out.push((a, b));
                }
                at = next;
            }
            if !at.is_finite() || at <= start_at {
                break;
            }
        }
    }
}

impl Painter<'_> {
    pub(super) fn hatch(&mut self, hatch: &Hatch, look: &Look, go: &Transform) {
        let way = Way::plane(go, hatch.normal, hatch.elevation);
        let size = way.scale().max(1e-12);
        let rings = rings(hatch, size);
        if hatch.is_solid || hatch.gradient_color.enabled || hatch.pattern.lines.is_empty() {
            let mut steps = Vec::new();
            for ring in &rings {
                steps.extend(way.put(straight(ring, Ends::Shut)));
            }
            let gray = if hatch.gradient_color.enabled {
                0.75
            } else {
                look.gray
            };
            if !steps.is_empty() {
                self.push(Mark::Shade { steps, gray });
            }
            return;
        }
        let mut drawn = Vec::new();
        for line in &hatch.pattern.lines {
            bar_steps(line, &rings, &way, &mut drawn);
            if drawn.len() > MOST {
                self.miss("a hatch too fine to print", 1);
                return;
            }
        }
        if !drawn.is_empty() {
            self.push(Mark::Line {
                steps: drawn,
                width: look.width,
                dash: Vec::new(),
            });
        }
    }
}

fn bar_steps(line: &HatchPatternLine, rings: &[Vec<P2>], way: &Way, out: &mut Vec<Step>) {
    let (sin, cos) = line.angle.rem_euclid(TAU).sin_cos();
    let into = |p: P2| {
        let (x, y) = (p.x - line.base_point.x, p.y - line.base_point.y);
        P2::new(x.mul_add(cos, y * sin), y.mul_add(cos, -(x * sin)))
    };
    let mut edges = Vec::new();
    for ring in rings {
        let next = ring.iter().cycle().skip(1);
        edges.extend(ring.iter().zip(next).map(|(a, b)| (into(*a), into(*b))));
    }
    let slide = line.offset.x.mul_add(cos, line.offset.y * sin);
    let gap = line.offset.y.mul_add(cos, -(line.offset.x * sin));
    if !gap.is_finite() || !way.scale().is_finite() || gap.abs() * way.scale() < 0.02 {
        return;
    }
    let highs = edges.iter().map(|(a, _)| a.y);
    let (low, high) = highs.fold((f64::MAX, f64::MIN), |(low, high), v| {
        (low.min(v), high.max(v))
    });
    if !low.is_finite() || !high.is_finite() || low > high {
        return;
    }
    let local = way.turned(line.base_point.x, line.base_point.y, line.angle);
    let mut bars = Bars { line, phase: 0.0 };
    let ascending = gap > 0.0;
    let mut sweep_edges: Vec<(f64, f64, P2, P2)> = edges
        .iter()
        .copied()
        .filter(|(a, b)| a.y.is_finite() && b.y.is_finite() && a.y.min(b.y) < a.y.max(b.y))
        .map(|(a, b)| (a.y.min(b.y), a.y.max(b.y), a, b))
        .collect();
    if ascending {
        sweep_edges.sort_unstable_by(|x, y| x.0.total_cmp(&y.0));
    } else {
        sweep_edges.sort_unstable_by(|x, y| y.1.total_cmp(&x.1));
    }
    let mut active_hi: Vec<f64> = Vec::with_capacity(sweep_edges.len().min(64));
    let mut active: Vec<(P2, P2)> = Vec::with_capacity(sweep_edges.len().min(64));
    let mut cursor = 0_usize;
    let mut hits: Vec<f64> = Vec::with_capacity(sweep_edges.len().min(64));
    let mut spans: Vec<(f64, f64)> = Vec::with_capacity(sweep_edges.len().min(32));
    let mut found: Vec<(f64, f64)> = Vec::with_capacity(sweep_edges.len().min(64));
    let mut index = if ascending { low / gap } else { high / gap }.ceil();
    if !index.is_finite() {
        return;
    }
    loop {
        let level = index.mul_add(gap, 1e-9);
        if !level.is_finite()
            || level < low - gap.abs()
            || level > high + gap.abs()
            || out.len() > MOST
        {
            return;
        }
        if ascending {
            while let Some(&(lo, hi, a, b)) = sweep_edges.get(cursor) {
                if lo > level {
                    break;
                }
                if hi >= level {
                    active_hi.push(hi);
                    active.push((a, b));
                }
                cursor += 1;
            }
            let mut k = 0_usize;
            while k < active.len() {
                let keep = active_hi.get(k).is_some_and(|&hi| hi >= level);
                if keep {
                    k += 1;
                } else {
                    active_hi.swap_remove(k);
                    active.swap_remove(k);
                }
            }
        } else {
            while let Some(&(lo, hi, a, b)) = sweep_edges.get(cursor) {
                if hi < level {
                    break;
                }
                if lo <= level {
                    active_hi.push(lo);
                    active.push((a, b));
                }
                cursor += 1;
            }
            let mut k = 0_usize;
            while k < active.len() {
                let keep = active_hi.get(k).is_some_and(|&lo| lo <= level);
                if keep {
                    k += 1;
                } else {
                    active_hi.swap_remove(k);
                    active.swap_remove(k);
                }
            }
        }
        bars.phase = index * slide;
        found.clear();
        Bars::spans_into(&active, level, &mut hits, &mut spans);
        for &span in &spans {
            bars.dashes(span, &mut found);
        }
        for &(from, to) in &found {
            out.push(Step::Move(local.at(from, level)));
            out.push(Step::Line(local.at(to, level)));
        }
        let next_index = index + 1.0;
        if next_index <= index || !next_index.is_finite() {
            return;
        }
        index = next_index;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dashes_and_bars_terminate_on_nan_and_huge_coordinates() {
        let line = HatchPatternLine {
            angle: 0.0,
            base_point: acadrust::types::Vector2::new(0.0, 0.0),
            dash_lengths: vec![1.0, -1.0],
            offset: acadrust::types::Vector2::new(f64::NAN, 1.0),
        };
        let bars = Bars {
            line: &line,
            phase: 0.0,
        };
        let mut segs = Vec::new();
        bars.dashes((1e16, 1e16 + 10.0), &mut segs);
        bars.dashes((f64::NAN, 10.0), &mut segs);

        let way = Way::plane(&Transform::default(), acadrust::types::Vector3::UNIT_Z, 0.0);
        let mut out = Vec::new();
        let ring = vec![
            P2::new(0.0, 0.0),
            P2::new(10.0, 0.0),
            P2::new(10.0, 10.0),
            P2::new(0.0, 10.0),
        ];
        bar_steps(&line, &[ring], &way, &mut out);
        assert!(out.is_empty());
    }
}
