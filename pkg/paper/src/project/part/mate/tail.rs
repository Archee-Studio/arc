use std::f64::consts::TAU;

use arc_machine::{Node, Quantity};
use arc_kernel::solid::{Body, Box3, V3};

use crate::layout::marks::{Size, Written};
use crate::project::part::axle::Axle;
use crate::project::part::mate::{NEAR, STEPS, Seat, SeatKind, seats};

const SHOWN: f64 = 0.4;
const AROUND: u32 = 8;
const WIDER: [f64; 2] = [1.2, 2.5];
const STRIDE: f64 = 0.2;
const EDGE: f64 = 0.01;

pub(crate) struct Tail {
    pub(crate) from: V3,
    pub(crate) to: V3,
    pub(crate) around: Box3,
    pub(crate) size: Size,
}

fn far(body: &Body, axle: &Axle, side: f64, r: f64) -> Option<f64> {
    let bounds = body.bounds()?;
    let way = axle.way * side;
    let along = bounds.corners().map(|p| (p - axle.at).dot(way));
    let low = along.iter().copied().fold(f64::MAX, f64::min);
    let high = along.iter().copied().fold(f64::MIN, f64::max);
    let by = bounds.middle() - axle.at;
    if (by - way * way.dot(by)).size() < NEAR {
        return Some(high);
    }
    let (one, two) = (way.normal(), way.cross(way.normal()));
    let over = |across: V3| {
        let spots = bounds.corners().map(|p| (p - axle.at).dot(across));
        spots.iter().any(|at| *at < 0.0) && spots.iter().any(|at| *at > 0.0)
    };
    if !over(one) || !over(two) {
        return None;
    }
    let [_, wider] = WIDER;
    let reach = r * wider + 1e-3;
    let a = axle.at + way * low;
    let b = axle.at + way * high;
    let pad = V3::new(reach, reach, reach);
    let zone = Box3 {
        low: V3::new(a.x.min(b.x), a.y.min(b.y), a.z.min(b.z)) - pad,
        high: V3::new(a.x.max(b.x), a.y.max(b.y), a.z.max(b.z)) + pad,
    };
    let near: Vec<_> = body
        .leaves
        .iter()
        .filter(|leaf| leaf.bounds.meets(&zone, 0.0))
        .collect();
    if !near.iter().any(|leaf| !leaf.cut) {
        return None;
    }
    let held = |p: V3| {
        let mut inside = false;
        for leaf in &near {
            if (leaf.cut || !inside) && leaf.contains(p) {
                if leaf.cut {
                    return false;
                }
                inside = true;
            }
        }
        inside
    };
    let round = |at: f64| {
        WIDER.iter().any(|wide| {
            let mut count = 0_u32;
            for turn in 0..AROUND {
                let spin = TAU * f64::from(turn) / f64::from(AROUND);
                let (sin, cos) = spin.sin_cos();
                let spot = axle.at + way * at + (one * cos + two * sin) * (r * wide);
                if held(spot) {
                    count += 1;
                    if count * 2 >= AROUND {
                        return true;
                    }
                }
            }
            false
        })
    };
    let step = STRIDE * r;
    if !r.is_finite()
        || r <= 0.0
        || !low.is_finite()
        || !high.is_finite()
        || high <= low
        || !step.is_finite()
        || step <= 0.0
    {
        return None;
    }
    let mut at = high - EDGE;
    while !round(at) {
        let next = at - step;
        if !next.is_finite() || next >= at || next < low {
            return None;
        }
        at = next;
    }
    let (mut held, mut free) = (at, (at + step).min(high));
    for _ in 0..STEPS {
        let middle = f64::midpoint(held, free);
        if round(middle) {
            held = middle;
        } else {
            free = middle;
        }
    }
    Some((held * 1e3).round() / 1e3)
}

pub(crate) fn tails(root: &Node, bodies: &[Body], axles: &[Axle], written: &Written) -> Vec<Tail> {
    let seats = seats(root, bodies);
    let mut out = Vec::new();
    for axle in axles {
        let on = |seat: &&Seat<'_>| {
            seat.kind == SeatKind::Pin
                && axle.group.contains(&seat.body)
                && seat.way.cross(axle.way).size() < 1e-6
        };
        for side in [-1.0, 1.0] {
            let outer = |seat: &Seat<'_>| {
                let start = (seat.from - axle.at).dot(axle.way);
                let end = start + seat.way.dot(axle.way) * seat.long;
                (side * start, side * end)
            };
            let last = seats.iter().filter(on).max_by(|a, b| {
                let far = |seat: &Seat<'_>| outer(seat).0.max(outer(seat).1);
                far(a).total_cmp(&far(b))
            });
            let Some(seat) = last.filter(|seat| axle.owns(seat.body)) else {
                continue;
            };
            let (one, two) = outer(seat);
            let (near, end) = (one.min(two), one.max(two));
            let others = bodies.iter().enumerate();
            let start = others
                .filter(|(index, _)| *index != seat.body)
                .filter_map(|(_, body)| far(body, axle, side, seat.r))
                .fold(near, f64::max);
            if end - start < 2.0 * SHOWN * seat.r {
                continue;
            }
            let spot = |along: f64| axle.at + axle.way * (side * along);
            let (from, to) = (spot(start), spot(end));
            let Some(around) = bodies.get(seat.body).and_then(Body::bounds) else {
                continue;
            };
            let number = written.number(&Quantity::length(2.0 * seat.r));
            let fit = seat.fit.map_or_else(String::new, |fit| format!(" {fit}"));
            out.push(Tail {
                from,
                to,
                around,
                size: Size::Round {
                    from,
                    to,
                    r: seat.r,
                    label: format!("\u{2300}{number}{fit}"),
                    value: 2.0 * seat.r,
                    hole: false,
                    at: None,
                    twins: Vec::new(),
                    path: seat.path.to_owned(),
                    own: true,
                    kind: (0, false),
                },
            });
        }
    }
    out
}
