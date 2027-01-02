use arc_kernel::solid::{Body, Box3, FeatureKind, Leaf, Pose, Shape, Trim, V3};

use super::ball::{Bar, balls};
use super::clip::Clip;
use super::face::planes;
use super::fill::Fill;
use super::made::Made;

const PEEK: f64 = 2e-3;
const TIGHT: f64 = 0.05;
const REACH: f64 = 3.0;
const STEPS: i32 = 48;
const FADE: f64 = 16.0;
const FACING: f64 = 0.15;
const ALONG: [f64; 7] = [0.08, 0.22, 0.36, 0.5, 0.64, 0.78, 0.92];
const DEEP: [f64; 3] = [0.25, 0.65, 0.97];
const STATIONS: [f64; 9] = [0.02, 0.1, 0.2, 0.35, 0.5, 0.65, 0.8, 0.9, 0.98];
const SHORT: f64 = 0.5;
const LOW: f64 = 0.03;
const STEEP: f64 = 0.2;
const ALIKE: f64 = 0.999;
const SNAP: f64 = 0.5;
const HIGH: [f64; 2] = [0.15, 0.6];

pub(super) struct Metal<'o> {
    pub(super) bodies: Vec<&'o Body>,
    pub(super) fills: Vec<Leaf>,
    pub(super) holes: &'o [Leaf],
}

struct Near<'o> {
    bodies: Vec<Body>,
    fills: Vec<&'o Leaf>,
    holes: Vec<&'o Leaf>,
}

impl Metal<'_> {
    fn near(&self, area: &Box3) -> Near<'_> {
        let meets = |leaf: &&Leaf| leaf.bounds.meets(area, TIGHT);
        let bodies = self.bodies.iter().map(|body| Body {
            path: String::new(),
            leaves: body.leaves.iter().filter(meets).cloned().collect(),
        });
        Near {
            bodies: bodies.filter(|body| !body.leaves.is_empty()).collect(),
            fills: self.fills.iter().filter(meets).collect(),
            holes: self.holes.iter().filter(meets).collect(),
        }
    }
}

impl Near<'_> {
    fn holds(&self, p: V3) -> bool {
        (self.bodies.iter().any(|body| body.contains(p))
            || self.fills.iter().any(|leaf| leaf.contains(p)))
            && !self.holes.iter().any(|leaf| leaf.contains(p))
    }

    fn faces(&self) -> Vec<Pose> {
        let leaves = self.bodies.iter().flat_map(|body| &body.leaves);
        let leaves = leaves.chain(self.holes.iter().copied());
        let each = leaves.flat_map(|leaf| {
            let own = planes(&leaf.shape).into_iter();
            let own = own.map(|face| (leaf.pose.then(&face), leaf.cut));
            let trims = leaf.trims.iter().flat_map(|trim| {
                let pose = leaf.pose.then(&trim.pose);
                let each = planes(&trim.shape).into_iter();
                each.map(move |face| (pose.then(&face), !leaf.cut))
            });
            own.chain(trims).collect::<Vec<_>>()
        });
        each.map(|(face, cut)| {
            if cut {
                Pose::new(face.at, -face.x, face.y)
            } else {
                face
            }
        })
        .collect()
    }
}

struct Cap {
    corner: V3,
    way: V3,
    sides: [V3; 2],
    spots: Vec<V3>,
}

pub(super) fn size(fill: &Fill) -> f64 {
    width(&fill.shape)
}

fn width(shape: &Shape) -> f64 {
    let mut edges = shape.outline().edges();
    edges
        .find_map(|edge| edge.round())
        .map_or(0.0, |round| round.radius)
}

fn cap(fill: &Fill, end: bool) -> Option<Cap> {
    section(fill, if end { 1.0 } else { 0.0 })
}

fn section(fill: &Fill, part: f64) -> Option<Cap> {
    let end = part > 0.5;
    let outline = fill.shape.outline();
    let [corner, floor, wall] = outline.vertices.as_slice() else {
        return None;
    };
    let (seat, way) = match &fill.shape {
        Shape::Extrude { length, .. } => {
            let way = if end { V3::X } else { -V3::X };
            (Pose::shift(V3::X * (*length * part)), way)
        }
        Shape::Turn { sweep, .. } => {
            let seat = Pose::about_x(*sweep * part);
            let way = Pose::new(V3::default(), seat.y, seat.z);
            (way, if end { seat.z } else { -seat.z })
        }
        Shape::Loft { .. } | Shape::Sweep { .. } | Shape::Shell { .. } => return None,
    };
    let place = |x: f64, y: f64| {
        let local = match &fill.shape {
            Shape::Extrude { .. } => seat.at + V3::new(0.0, x, y),
            Shape::Turn { .. } => V3::X * x + seat.x * y,
            Shape::Loft { .. } | Shape::Sweep { .. } | Shape::Shell { .. } => V3::new(0.0, x, y),
        };
        fill.pose.apply(local)
    };
    let from = place(corner.x, corner.y);
    let arc = outline.edges().find(|edge| edge.round().is_some())?;
    let spots = ALONG.iter().flat_map(|s| {
        let (x, y) = arc.at(*s);
        let far = place(x, y);
        DEEP.iter().map(move |deep| from.mix(far, *deep))
    });
    Some(Cap {
        corner: from,
        way: fill.pose.turn(way),
        sides: [place(floor.x, floor.y) - from, place(wall.x, wall.y) - from],
        spots: spots.collect(),
    })
}

fn whole(fill: &Fill) -> bool {
    let leaf = fill.leaf();
    let full = STATIONS.iter().filter_map(|part| {
        let cap = section(fill, *part)?;
        Some(cap.spots.iter().all(|p| leaf.contains(*p)))
    });
    let full: Vec<bool> = full.collect();
    let first = full.iter().position(|full| *full);
    let last = full.iter().rposition(|full| *full);
    let Some((first, last)) = first.zip(last) else {
        return false;
    };
    full.iter().take(last).skip(first).all(|full| *full)
}

pub(super) fn sound(made: &Made) -> bool {
    made.fills.iter().all(whole)
}

fn short(fill: &Fill) -> bool {
    matches!(&fill.shape, Shape::Extrude { length, .. } if *length < SHORT * size(fill))
}

fn longer(fill: &Fill, end: bool, by: f64) -> Fill {
    let (shape, shift) = match &fill.shape {
        Shape::Extrude { outline, length } => (
            Shape::Extrude {
                outline: outline.clone(),
                length: length + by,
            },
            Pose::shift(V3::X * -by),
        ),
        Shape::Turn { outline, sweep } => (
            Shape::Turn {
                outline: outline.clone(),
                sweep: sweep + by,
            },
            Pose::about_x(-by),
        ),
        other => (other.clone(), Pose::default()),
    };
    let pose = if end {
        fill.pose
    } else {
        fill.pose.then(&shift)
    };
    let trims = fill.trims.iter().map(|trim| Trim {
        pose: pose.inverse().then(&fill.pose.then(&trim.pose)),
        ..trim.clone()
    });
    Fill {
        shape,
        pose,
        trims: trims.collect(),
    }
}

fn wide(fill: &Fill) -> f64 {
    match &fill.shape {
        Shape::Extrude { .. } => 1.0,
        Shape::Turn { outline, .. } => outline
            .vertices
            .iter()
            .map(|vertex| vertex.y)
            .fold(PEEK, f64::max),
        Shape::Loft { .. } | Shape::Sweep { .. } | Shape::Shell { .. } => 1.0,
    }
}

fn buried(fill: &Fill, end: bool, base: &Near<'_>, more: &[&Leaf]) -> Option<Fill> {
    let most = REACH * size(fill) / wide(fill);
    let holds = |p: V3| base.holds(p) || more.iter().any(|leaf| leaf.contains(p));
    let count = cap(fill, end)?.spots.len();
    let mut met = vec![false; count];
    let mut steep = false;
    for step in 1..=STEPS {
        let by = most * (f64::from(step) / f64::from(STEPS)).powi(2);
        let next = longer(fill, end, by);
        let cap = cap(&next, end)?;
        for (met, p) in met.iter_mut().zip(&cap.spots) {
            let inside = holds(*p);
            if *met && !inside {
                return None;
            }
            *met = inside;
        }
        let [floor, wall] = cap.sides.map(V3::unit);
        let low = LOW * size(fill);
        let near = cap.corner + (floor + wall) * low;
        if !steep && base.holds(near) {
            steep = by * wide(fill) * STEEP < low;
            if !steep {
                return None;
            }
        }
        if steep && met.iter().all(|met| *met) {
            return Some(next);
        }
        let backs = [floor - wall, wall - floor].map(|way| cap.corner + way * PEEK);
        if !backs.into_iter().all(holds) {
            return None;
        }
    }
    None
}

fn flush(fill: &Fill, end: bool, cap: &Cap, near: &Near<'_>, more: &[&Leaf]) -> Option<Fill> {
    let straight = matches!(fill.shape, Shape::Extrude { .. });
    let [floor, wall] = cap.sides;
    let (a, b) = (floor.unit(), wall.unit());
    let own = (b * a.dot(b) - a).unit();
    let host = (a * a.dot(b) - b).unit();
    for face in near.faces() {
        let (at, out) = (face.at, face.x);
        let facing = out.dot(cap.way);
        let level = facing > 1.0 - 1e-6;
        if facing < FACING || !(straight || level) {
            continue;
        }
        let ahead = |p: V3| (at - p).dot(out) / facing;
        if ahead(cap.corner).abs() > TIGHT {
            continue;
        }
        let met = |p: V3| p + cap.way * ahead(p);
        let ends = |side: V3, inward: V3| {
            HIGH.iter().all(|high| {
                let p = met(cap.corner + side * *high + inward * PEEK);
                near.holds(p - out * PEEK) && !near.holds(p + out * PEEK)
            })
        };
        if !ends(wall, own) && !ends(floor, host) {
            continue;
        }
        let clear = cap.spots.iter().all(|p| {
            let p = met(*p) + out * PEEK;
            near.holds(p) || !more.iter().any(|leaf| leaf.contains(p))
        });
        if !clear {
            continue;
        }
        if level {
            return Some(fill.clone());
        }
        let tips = [cap.corner + floor, cap.corner + wall];
        let most = cap.spots.iter().chain(&tips);
        let most = most.map(|p| ahead(*p)).fold(0.0, f64::max);
        let more = if most > PEEK {
            longer(fill, end, 4.0f64.mul_add(PEEK, most))
        } else {
            fill.clone()
        };
        let span = more.shape.bounds().size().size();
        return Some(more.clipped(&[Clip::face(at, out)], 4.0 * span));
    }
    None
}

fn carver(cut: &Leaf, by: f64) -> Leaf {
    let (shape, shift) = match &cut.shape {
        Shape::Extrude { outline, length } => (
            Shape::Extrude {
                outline: outline.clone(),
                length: 2.0f64.mul_add(by, *length),
            },
            Pose::shift(V3::X * -by),
        ),
        Shape::Turn { .. } | Shape::Loft { .. } | Shape::Sweep { .. } | Shape::Shell { .. } => {
            (cut.shape.clone(), Pose::default())
        }
    };
    Leaf::new(String::new(), shape, cut.pose.then(&shift))
}

fn carved(fill: &Fill, end: bool, near: &Near<'_>) -> Option<Fill> {
    let most = FADE * size(fill) / wide(fill);
    let cuts = near.bodies.iter().flat_map(|body| &body.leaves);
    let holds = |p: V3| near.holds(p);
    'cuts: for cut in cuts.filter(|leaf| leaf.cut && leaf.trims.is_empty()) {
        let gone = carver(cut, 4.0 * size(fill));
        for step in 1..=STEPS {
            let by = most * f64::from(step) / f64::from(STEPS);
            let mut next = longer(fill, end, by);
            let cap = cap(&next, end)?;
            let [floor, wall] = cap.sides.map(V3::unit);
            if holds(cap.corner + (floor + wall) * (LOW * size(fill))) {
                continue 'cuts;
            }
            if cap.spots.iter().all(|p| gone.contains(*p) || holds(*p)) {
                next.trims.push(Trim {
                    shape: gone.shape.clone(),
                    pose: next.pose.inverse().then(&gone.pose),
                    kind: FeatureKind::Round,
                });
                return Some(next);
            }
            let backs = [floor - wall, wall - floor].map(|way| cap.corner + way * PEEK);
            if !backs.into_iter().all(holds) {
                continue 'cuts;
            }
        }
    }
    None
}

fn grazes(fill: &Fill, cap: &Cap, near: &Near<'_>, joints: &[Leaf]) -> bool {
    let low = LOW * size(fill);
    let [floor, wall] = cap.sides.map(V3::unit);
    let p = cap.corner + (floor + wall) * low - cap.way * (low / STEEP);
    let spot = Box3 {
        low: cap.corner,
        high: cap.corner,
    };
    let mut met = joints.iter().filter(|leaf| leaf.bounds.meets(&spot, PEEK));
    near.fills.iter().any(|leaf| leaf.contains(p))
        && !met.any(|leaf| (width(&leaf.shape) - size(fill)).abs() < 1e-9)
}

fn closed(
    fill: &Fill,
    end: bool,
    near: &Near<'_>,
    (more, joints): (&[&Leaf], &[Leaf]),
) -> Option<Fill> {
    let Some(mut cap) = cap(fill, end) else {
        return Some(fill.clone());
    };
    let whole = fill.leaf();
    let way = cap.way;
    cap.spots.retain(|p| whole.contains(*p - way * PEEK));
    if grazes(fill, &cap, near, joints) {
        return None;
    }
    let alike = |leaf: &&&Leaf| (width(&leaf.shape) - size(fill)).abs() < 1e-9;
    let same: Vec<&&Leaf> = more.iter().filter(alike).collect();
    let holds = |p: V3| near.holds(p) || same.iter().any(|leaf| leaf.contains(p));
    if cap.spots.iter().all(|p| holds(*p + way * PEEK)) {
        return Some(fill.clone());
    }
    buried(fill, end, near, more)
        .or_else(|| flush(fill, end, &cap, near, more))
        .or_else(|| carved(fill, end, near))
}

fn joined(fill: &Fill, end: bool, mates: &[(f64, Cap)]) -> Option<Fill> {
    let own = cap(fill, end)?;
    let alike = |a: V3, b: V3| a.unit().dot(b.unit()) > ALIKE;
    let [floor, wall] = own.sides;
    let same = |(r, mate): &&(f64, Cap)| {
        let [a, b] = mate.sides;
        (r - size(fill)).abs() < 1e-9
            && mate.way.dot(own.way) < -ALIKE
            && ((alike(a, floor) && alike(b, wall)) || (alike(a, wall) && alike(b, floor)))
    };
    let mut gaps = mates
        .iter()
        .filter(same)
        .map(|(_, mate)| mate.corner - own.corner);
    let gap = gaps.find(|gap| gap.size() < SNAP)?;
    let by = gap.dot(own.way);
    let straight = matches!(fill.shape, Shape::Extrude { .. });
    (straight && by.abs() > 1e-6).then(|| longer(fill, end, by))
}

pub(super) type Pair = (usize, usize);

pub(super) fn shut(mades: &mut [(Pair, &mut Made)], typed: &[Bar], metal: &Metal<'_>) -> bool {
    let mut bars = typed.to_vec();
    bars.extend(mades.iter().flat_map(|(_, made)| made.bars.iter().copied()));
    let round: Vec<Leaf> = balls(&bars).iter().map(Fill::leaf).collect();
    let leaves = |(_, made): &(Pair, &mut Made)| made.fills.iter().map(Fill::leaf).collect();
    let each: Vec<Vec<Leaf>> = mades.iter().map(leaves).collect();
    let fills = mades.iter().flat_map(|(_, made)| &made.fills);
    let mates = fills.flat_map(|fill| {
        let each = [false, true].map(|end| cap(fill, end).map(|cap| (size(fill), cap)));
        each.into_iter().flatten()
    });
    let mates: Vec<(f64, Cap)> = mates.collect();
    let mut torn: Vec<Pair> = Vec::new();
    for (index, (pair, made)) in mades.iter_mut().enumerate() {
        let mut open = Vec::new();
        for (at, fill) in made.fills.iter_mut().enumerate() {
            let far = V3::new(1.0, 1.0, 1.0) * (REACH * size(fill));
            let span = fill.leaf().bounds;
            let area = Box3 {
                low: span.low - far,
                high: span.high + far,
            };
            let near = metal.near(&area);
            let more = each.iter().enumerate().flat_map(|(nest, leaves)| {
                let leaves = leaves.iter().enumerate();
                leaves.filter(move |(step, _)| (nest, *step) != (index, at))
            });
            let more = more.map(|(_, leaf)| leaf).chain(&round);
            let more: Vec<&Leaf> = more.filter(|leaf| leaf.bounds.meets(&area, 0.0)).collect();
            for end in [false, true] {
                if let Some(next) = joined(fill, end, &mates) {
                    *fill = next;
                }
            }
            let start = Some(&*fill).filter(|fill| !short(fill));
            let start = start.and_then(|fill| closed(fill, false, &near, (&more, &round)));
            let both = start.and_then(|fill| closed(&fill, true, &near, (&more, &round)));
            match both {
                Some(next) => *fill = next,
                None => open.push(at),
            }
        }
        if !open.is_empty() && !torn.contains(pair) {
            torn.push(*pair);
            made.lose(&open);
        }
    }
    torn.is_empty()
}
