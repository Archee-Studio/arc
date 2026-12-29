use std::f64::consts::{FRAC_PI_2, PI, TAU};

use crate::lower::Value;
use arc_kernel::solid::{Box3, Shape, V3};

use crate::layout::marks::measure::{Seat, Size, Tape};
use crate::layout::marks::trace::tidy;

pub(crate) fn tight(shape: &Shape) -> Box3 {
    let Shape::Turn { outline, sweep } = shape else {
        return shape.bounds();
    };
    if *sweep >= TAU {
        return shape.bounds();
    }
    let (low, high) = outline.bounds();
    let quarters = [1.0, 2.0, 3.0].map(|step| step * FRAC_PI_2);
    let turns = quarters.into_iter().filter(|turn| turn < sweep);
    let turns = turns.chain([0.0, *sweep]);
    let spots = turns.flat_map(|turn| {
        let (sin, cos) = turn.sin_cos();
        [low.1, high.1].map(|r| V3::new(low.0, r * cos, r * sin))
    });
    let spots: Vec<V3> = spots.collect();
    let ends = spots.iter().map(|p| V3::new(high.0, p.y, p.z));
    Box3::around(spots.iter().copied().chain(ends)).unwrap_or_else(|| shape.bounds())
}

fn near(a: (f64, f64), b: (f64, f64)) -> bool {
    (a.0 - b.0).hypot(a.1 - b.1) < 1e-6
}

fn neat(turn: f64) -> bool {
    let half = turn.to_degrees() * 2.0;
    (half - half.round()).abs() < 1e-3
}

type Slant = ((f64, f64), (f64, f64), f64);
type Corners<'c> = ((f64, f64), &'c [(f64, f64)]);
type Pick<'p> = &'p dyn Fn(&(f64, f64)) -> f64;

impl Tape<'_> {
    pub(crate) fn slanted(
        &mut self,
        seat: &Seat<'_>,
        length: f64,
        (low, corners): Corners<'_>,
        distinct: impl Fn(Pick<'_>, f64) -> Vec<f64>,
    ) -> [Vec<f64>; 2] {
        let next = corners.iter().cycle().skip(1);
        let all_slants: Vec<Slant> = corners
            .iter()
            .zip(next)
            .filter_map(|(a, b)| {
                let (a, b) = if a.0 <= b.0 { (*a, *b) } else { (*b, *a) };
                let turn = (b.1 - a.1).atan2(b.0 - a.0);
                let level = turn.abs() < 1e-6 || (turn.abs() - FRAC_PI_2).abs() < 1e-6;
                (!level && !near(a, b)).then_some((a, b, turn))
            })
            .collect();
        let slants: Vec<Slant> = all_slants
            .iter()
            .copied()
            .filter(|(_, _, turn)| neat(*turn))
            .collect();
        let mut gone = false;
        let mut keep = |pick: Pick<'_>, low: f64| {
            let mut found = distinct(pick, low);
            found.retain(|value| {
                let at = |p: &(f64, f64)| (pick(p) - low - value).abs() < 1e-6;
                let follows = !tidy(*value) && slants.iter().any(|(a, b, _)| at(a) || at(b));
                gone |= follows;
                !follows
            });
            found
        };
        let kept = [keep(&|p| p.0, low.0), keep(&|p| p.1, low.1)];
        if all_slants.is_empty() || !self.wants("outline") {
            return kept;
        }
        let spot = |p: (f64, f64)| seat.pose.apply(V3::new(length, p.0, p.1));
        let multi = all_slants.len() >= 2;
        let mut told_len: Vec<f64> = Vec::new();
        for (a, b, turn) in &all_slants {
            let span_len = (b.0 - a.0).hypot(b.1 - a.1);
            let show = (multi && (neat(*turn) || tidy(span_len))) || (gone && tidy(span_len));
            if show
                && span_len > 1e-6
                && told_len.iter().all(|known| (known - span_len).abs() > 1e-3)
            {
                told_len.push(span_len);
                let ends = (V3::new(length, a.0, a.1), V3::new(length, b.0, b.1));
                self.span(seat, "outline", ends, self.written.length(span_len));
            }
        }
        let mut told_angle: Vec<f64> = Vec::new();
        let count = corners.len();
        if count >= 3 {
            for index in 0..count {
                let (Some(a), Some(b), Some(c)) = (
                    corners.get((index + count - 1) % count),
                    corners.get(index),
                    corners.get((index + 1) % count),
                ) else {
                    continue;
                };
                let leans = |p: &(f64, f64), q: &(f64, f64)| {
                    let turn = (q.1 - p.1).atan2(q.0 - p.0);
                    let level = turn.abs() < 1e-6 || (turn.abs() - FRAC_PI_2).abs() < 1e-6;
                    !level && !near(*p, *q)
                };
                if !leans(a, b) || !leans(b, c) {
                    continue;
                }
                let (ux, uy) = (a.0 - b.0, a.1 - b.1);
                let (vx, vy) = (c.0 - b.0, c.1 - b.1);
                let (lu, lv) = (ux.hypot(uy), vx.hypot(vy));
                if lu < 1e-6 || lv < 1e-6 {
                    continue;
                }
                let open = ((ux * vx + uy * vy) / (lu * lv)).clamp(-1.0, 1.0).acos();
                if open > 1e-3
                    && PI - open > 1e-3
                    && neat(open)
                    && told_angle.iter().all(|known| (known - open).abs() > 1e-6)
                {
                    told_angle.push(open);
                    let arms = (
                        spot((b.0 + ux / lu, b.1 + uy / lu)),
                        spot((b.0 + vx / lv, b.1 + vy / lv)),
                    );
                    self.sizes.push(Size::Angle {
                        center: spot(*b),
                        arms,
                        starts: (0.0, 0.0),
                        label: format!("{}\u{b0}", self.written.length(open.to_degrees())),
                    });
                }
            }
        }
        let mut told: Vec<f64> = Vec::new();
        for (a, _, turn) in slants {
            if told
                .iter()
                .any(|known| (known.abs() - turn.abs()).abs() < 1e-6)
            {
                continue;
            }
            told.push(turn);
            let way = |turn: f64| spot((a.0 + turn.cos(), a.1 + turn.sin()));
            self.sizes.push(Size::Angle {
                center: spot(a),
                arms: (way(0.0), way(turn)),
                starts: (0.0, 0.0),
                label: format!("{}\u{b0}", self.written.length(turn.to_degrees().abs())),
            });
        }
        kept
    }

    pub(crate) fn pipe(&mut self, seat: &Seat<'_>) {
        let Some(Value::List(stops)) = seat.node.fact("path") else {
            return;
        };
        let stops: Vec<V3> = stops
            .iter()
            .filter_map(|stop| match stop {
                Value::List(items) => {
                    let mut items = items.iter().filter_map(Value::number).map(|q| q.base);
                    Some(V3::new(items.next()?, items.next()?, items.next()?))
                }
                _ => None,
            })
            .collect();
        let first = self.sizes.len();
        for pair in stops.windows(2) {
            let [a, b] = *pair else { continue };
            let way = b - a;
            let steps = [V3::X * way.x, V3::Y * way.y, V3::Z * way.z];
            let written = steps.iter().all(|step| tidy(step.size()));
            if tidy(way.size()) || !written {
                self.span(seat, "path", (a, b), self.written.length(way.size()));
                continue;
            }
            let mut from = a;
            for step in steps {
                let label = self.written.length(step.size());
                self.span(seat, "path", (from, from + step), label);
                from = from + step;
            }
        }
        for size in self.sizes.iter_mut().skip(first) {
            if let Size::Span { base, .. } = size {
                base.centres = (true, true);
            }
        }
        if let (Some(d), Some([a, b])) = (seat.number("d"), stops.first_chunk()) {
            let way = (*b - *a).unit();
            let at = a.mix(*b, 0.3) + way.normal() * (d.base / 2.0);
            let bore = seat.number("bore").map_or_else(String::new, |bore| {
                format!(" x \u{2300}{}", self.written.number(bore))
            });
            self.sizes.push(Size::Note {
                at: seat.pose.apply(at),
                twins: Vec::new(),
                normal: V3::default(),
                label: format!("\u{2300}{}{bore}", self.written.number(d)),
            });
        }
        if let (Some(bend), Some([a, b, c])) = (seat.number("bend"), stops.first_chunk()) {
            let (way, next) = ((*b - *a).unit(), (*c - *b).unit());
            let normal = way.cross(next);
            let half = normal.size().atan2(way.dot(next)) / 2.0;
            let at = *b + (next - way).unit() * (bend.base * (1.0 / half.cos() - 1.0));
            self.note(seat, "bend", bend.base, at, normal.unit());
        }
    }
}
