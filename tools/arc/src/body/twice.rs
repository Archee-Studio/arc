use std::collections::BTreeSet;

use arc_design::{Design, Value};
use arc_solid::{Body, V3};

use crate::Cause;
use crate::Problem;
use crate::body::face::{Face, faces, meet};
use crate::body::seat::size;

const NEAR: f64 = 0.02;
const LEVEL: f64 = 0.05;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Seat {
    pub(crate) from: usize,
    pub(crate) to: usize,
    pub(crate) way: V3,
    pub(crate) at: f64,
    pub(crate) round: bool,
    pub(crate) spot: V3,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Double {
    Steps { first: Seat, second: Seat },
    Through { first: Seat, second: Seat },
}

pub(crate) fn gives(design: &Design, body: &Body) -> bool {
    let own = body.path.split('#').next().unwrap_or("");
    let mut nodes = design.root.walk();
    nodes.find(|node| node.path == own).is_some_and(|node| {
        ["bends", "adjusts"]
            .iter()
            .any(|name| matches!(node.fact(name), Some(Value::Flag(true))))
    })
}

pub(crate) fn seats(bodies: &[Body]) -> Vec<Seat> {
    let known: Vec<(Vec<Face>, _)> = bodies
        .iter()
        .map(|body| (faces(body), body.bounds()))
        .collect();
    let mut out: Vec<Seat> = Vec::new();
    for (i, (a, (ours, span))) in bodies.iter().zip(&known).enumerate() {
        for (j, (b, (theirs, other))) in bodies.iter().zip(&known).enumerate().skip(i + 1) {
            let (Some(span), Some(other)) = (span, other) else {
                continue;
            };
            if !span.meets(other, NEAR) {
                continue;
            }
            let start = out.len();
            for one in ours.iter().filter(|face| reaches(face, other)) {
                let seen = |seat: &Seat| {
                    seat.way.dot(one.way) > 1.0 - 1e-6 && (seat.at - one.at).abs() < LEVEL
                };
                if out.iter().skip(start).any(seen) {
                    continue;
                }
                let met = theirs
                    .iter()
                    .find_map(|two| Some((two, meet((a, one), (b, two))?)));
                out.extend(met.map(|(two, spot)| Seat {
                    from: i,
                    to: j,
                    way: one.way,
                    at: one.at,
                    round: one.round && two.round,
                    spot,
                }));
            }
        }
    }
    let back: Vec<Seat> = out
        .iter()
        .map(|seat| Seat {
            from: seat.to,
            to: seat.from,
            way: -seat.way,
            at: -seat.at,
            round: seat.round,
            spot: seat.spot,
        })
        .collect();
    out.extend(back);
    out
}

fn reaches(face: &Face, span: &arc_solid::Box3) -> bool {
    let ends = span.corners().map(|corner| corner.dot(face.way));
    let low = ends.iter().copied().fold(f64::INFINITY, f64::min);
    let high = ends.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    face.at > low - NEAR && face.at < high + NEAR
}

fn alike(a: &Seat, b: &Seat) -> bool {
    a.way.dot(b.way) > 1.0 - 1e-6
}

fn beneath(seats: &[Seat], start: &Seat, end: usize) -> Option<Seat> {
    let next = |now: usize| {
        seats
            .iter()
            .filter(move |seat| seat.from == now && alike(seat, start))
    };
    if let Some(seat) = next(start.to).find(|seat| seat.to == end) {
        return Some(*seat);
    }
    let mut seen = BTreeSet::from([start.from, start.to]);
    let mut open = vec![start.to];
    while let Some(now) = open.pop() {
        for seat in next(now).filter(|seat| seat.round) {
            if seat.to == end {
                return Some(*seat);
            }
            if seen.insert(seat.to) {
                open.push(seat.to);
            }
        }
    }
    None
}

fn through(seats: &[Seat], first: Seat, second: Seat) -> Option<Double> {
    let deep = beneath(seats, &second, first.to)?;
    let level = |a: f64, b: f64| (a - b).abs() < LEVEL;
    let flush = level(first.at, second.at) || level(first.at, deep.at);
    (!flush).then_some(Double::Through { first, second })
}

pub(crate) fn doubles(seats: &[Seat], stiff: impl Fn(usize) -> bool) -> Vec<Double> {
    let firm = seats
        .iter()
        .filter(|seat| stiff(seat.from) && stiff(seat.to));
    let seats: Vec<Seat> = firm.copied().collect();
    let mut out = Vec::new();
    for (index, first) in seats.iter().enumerate() {
        let next = seats.iter().enumerate().skip(index + 1);
        let pairs = next.filter(|(_, two)| two.from == first.from && alike(first, two));
        for (_, second) in pairs {
            let (first, second) = (*first, *second);
            if first.to == second.to {
                if first.from < first.to {
                    out.push(Double::Steps { first, second });
                }
            } else {
                out.extend(
                    through(&seats, first, second).or_else(|| through(&seats, second, first)),
                );
            }
        }
    }
    out
}

pub(crate) fn way(toward: V3) -> &'static str {
    let (x, y, z) = (toward.x.abs(), toward.y.abs(), toward.z.abs());
    let (size, low, high) = if x >= y && x >= z {
        (toward.x, "left", "right")
    } else if y >= z {
        (toward.y, "front", "back")
    } else {
        (toward.z, "bottom", "top")
    };
    if size > 0.0 { high } else { low }
}

pub(crate) fn place(spot: V3) -> String {
    let [x, y, z] = [spot.x, spot.y, spot.z].map(size);
    format!("[{x}, {y}, {z}] mm")
}

pub(crate) fn twice(design: &Design, bodies: &[Body]) -> Vec<Problem> {
    let soft: Vec<bool> = bodies.iter().map(|body| gives(design, body)).collect();
    let found = doubles(&seats(bodies), |index| soft.get(index) == Some(&false));
    let name = |index: usize| bodies.get(index).map_or("", |body| body.path.as_str());
    let part = |index: usize| name(index).split('#').next().unwrap_or("");
    let bulk = |index: usize| {
        let span = bodies.get(index).and_then(Body::bounds);
        span.map_or(0.0, |span| {
            let size = span.size();
            size.x * size.y * size.z
        })
    };
    let mut known: BTreeSet<BTreeSet<&str>> = BTreeSet::new();
    let mut out: Vec<Problem> = Vec::new();
    for double in found {
        let (Double::Steps { first, second } | Double::Through { first, second }) = double;
        let turned = bulk(first.to) < bulk(first.from);
        let (rider, host, toward) = if turned {
            (first.to, first.from, -first.way)
        } else {
            (first.from, first.to, first.way)
        };
        let told = match double {
            Double::Steps { .. } => {
                format!("{} mm apart in height", size((first.at - second.at).abs()))
            }
            Double::Through { .. } => format!("once directly and once through {}", name(second.to)),
        };
        let at = name(rider);
        let own = part(rider);
        let set = [first.from, first.to, second.to].map(part);
        if !known.insert(BTreeSet::from(set)) {
            continue;
        }
        let message = format!(
            "{at} is seated twice on {} toward the {}: near {} and near {}, {told}; by their tolerances only one of the two will touch",
            name(host),
            way(toward),
            place(first.spot),
            place(second.spot),
        );
        let (file, line) = design.line(own).unwrap_or((design.file.as_str(), 1));
        out.push(Problem {
            cause: Cause::Clash,
            file: file.to_owned(),
            line,
            at: own.to_owned(),
            message,
            fix: "seat it once and leave a gap at the other, larger than both tolerances; if a part between them is fitted, squeezed or preloaded on purpose, write `adjusts = true` in that part".to_owned(),
        });
    }
    out
}
