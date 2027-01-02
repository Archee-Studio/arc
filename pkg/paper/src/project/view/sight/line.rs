use std::f64::consts::{FRAC_PI_2, TAU};

use arc_kernel::solid::{Body, Box3, Curve, FeatureKind, Leaf, Shape, V3, seams};

pub(crate) use crate::ink::flat::{P2, Path2};
use crate::project::view::sight::Plane;
use crate::project::view::sight::ring::NEAR;

const STEP: f64 = 0.05;
const ON: f64 = 0.01;
const SQUARE: f64 = 1e-3;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Plain,
    Fine,
    Tooth,
    Bore,
    Runout,
}

pub(crate) struct Line {
    pub(crate) curve: Curve,
    pub(crate) outline: bool,
    pub(crate) kind: Kind,
    pub(crate) owners: [Option<usize>; 2],
    pub(crate) tails: Vec<(V3, V3)>,
    pub(crate) caps: Vec<Stub>,
}

impl Line {
    const fn of(mut self, one: Option<usize>, two: Option<usize>) -> Self {
        self.owners = [one, two];
        self
    }

    fn before(mut self, tails: &[(V3, V3)]) -> Self {
        if let Some(area) = self.curve.bounds().filter(|_| self.kind != Kind::Runout) {
            let met = |(a, b): &&(V3, V3)| area.holds(a.mix(*b, 0.5), ON);
            self.tails.extend(tails.iter().filter(met));
        }
        self
    }

    pub(crate) fn ends_before(&self, p: V3) -> bool {
        self.caps.iter().any(|cap| cap.on(p)) || self.tails.iter().any(|(a, b)| {
            let (way, size) = ((*b - *a).unit(), (*b - *a).size());
            let along = (p - *a).dot(way).clamp(0.0, size);
            (p - *a - way * along).size() < ON
        })
    }
}

fn reaches(plane: &Plane, (a, b): (&Box3, &Box3)) -> bool {
    let low = V3::new(
        a.low.x.max(b.low.x),
        a.low.y.max(b.low.y),
        a.low.z.max(b.low.z),
    );
    let high = V3::new(
        a.high.x.min(b.high.x),
        a.high.y.min(b.high.y),
        a.high.z.min(b.high.z),
    );
    let reach = Box3 { low, high }
        .corners()
        .map(|p| plane.toward.dot(p - plane.at));
    let (near, far) = reach.iter().fold((f64::MAX, f64::MIN), |(near, far), d| {
        (near.min(*d), far.max(*d))
    });
    near <= 1e-3 && far >= -1e-3
}

pub(crate) fn curves(
    body: &Body,
    body_shells: &[Vec<Leaf>],
    index: usize,
    toward: V3,
    only: Option<&Plane>,
) -> (Vec<Line>, usize) {
    let mut out = Vec::new();
    let mut side_count = 0;
    if let Some(leaf) = body.leaves.get(index).filter(|leaf| !melted(leaf)) {
        let shells = body_shells.get(index).map_or(&[][..], Vec::as_slice);
        let mine = |curve: Curve| edge(curve).of(Some(index), None);
        out.extend(
            sides(leaf, toward)
                .into_iter()
                .map(|line| line.of(Some(index), None)),
        );
        let (own, spared): (Vec<_>, Vec<_>) =
            shells.iter().partition(|shell| shell.path == leaf.path);
        for shell in own {
            out.extend(
                sides(shell, toward)
                    .into_iter()
                    .map(|line| line.of(Some(index), None)),
            );
            if dying(leaf, shell) {
                out.extend(runout(leaf, shell, toward));
            } else {
                out.extend(seams(leaf, shell).into_iter().map(mine));
            }
        }
        side_count = out.len();
        for shell in spared {
            out.extend(seams(leaf, shell).into_iter().map(mine));
        }
        for (at, shell) in shells.iter().enumerate() {
            let rest = shells.iter().skip(at + 1);
            let rest = rest.filter(|other| !(leaf.cut && rounded(shell) && rounded(other)));
            out.extend(rest.flat_map(|other| seams(shell, other)).map(mine));
        }
        let kept =
            |other: &Leaf| only.is_none_or(|plane| reaches(plane, (&leaf.bounds, &other.bounds)));
        for (other_idx, other) in body.leaves.iter().enumerate().skip(index + 1) {
            if melted(other) || !kept(other) || (soft(leaf) && soft(other)) {
                continue;
            }
            let ours = |curve: Curve| edge(curve).of(Some(index), Some(other_idx));
            out.extend(seams(leaf, other).into_iter().map(ours));
            for shell in shells {
                out.extend(seams(shell, other).into_iter().map(ours));
            }
            let other_shells = body_shells.get(other_idx).map_or(&[][..], Vec::as_slice);
            for shell in other_shells {
                out.extend(seams(leaf, shell).into_iter().map(ours));
                let both = shells.iter().flat_map(|own| seams(own, shell));
                out.extend(both.map(ours));
            }
        }
    }
    let toes = toes(body);
    if toes.len() > 1 {
        let mut rest = out.split_off(side_count);
        out.retain(|line| !wrapped(line, &toes));
        rest.retain(|line| !wrapped(line, &toes));
        side_count = out.len();
        out.append(&mut rest);
    }
    let stubs = stubs(body, toward);
    if !stubs.is_empty() {
        let mut rest = out.split_off(side_count);
        let gone = |line: &Line, stub: &Stub| (stub.cap || !line.outline) && stub.holds(line);
        let stays = |line: &Line| !stubs.iter().any(|stub| gone(line, stub));
        out.retain(stays);
        rest.retain(stays);
        side_count = out.len();
        out.append(&mut rest);
        for line in out.iter_mut().filter(|line| !line.outline) {
            let area = line.curve.bounds();
            let near = |stub: &&Stub| stub.cap && area.is_some_and(|area| area.meets(&stub.area, NEAR));
            line.caps = stubs.iter().filter(near).copied().collect();
        }
    }
    let ends: Vec<(&Leaf, &Leaf)> = body
        .leaves
        .iter()
        .zip(body_shells)
        .flat_map(|(leaf, shells)| shells.iter().map(move |shell| (leaf, shell)))
        .filter(|(leaf, shell)| dying(leaf, shell))
        .collect();
    if ends.is_empty() {
        return (out, side_count);
    }
    let tails: Vec<(V3, V3)> = ends
        .iter()
        .filter_map(|(leaf, shell)| Some(foot(leaf, shell, toward)?.tail()))
        .collect();
    let sides = out.len() - side_count;
    out.retain(|line| {
        line.kind == Kind::Runout || !ends.iter().any(|(leaf, shell)| fades(line, leaf, shell))
    });
    let side_count = out.len().saturating_sub(sides);
    let out = out.into_iter().map(|line| line.before(&tails)).collect();
    (out, side_count)
}

fn fades(line: &Line, leaf: &Leaf, shell: &Leaf) -> bool {
    let spots = [0.02, 0.35, 0.65, 0.98].map(|t| line.curve.at(t));
    let high = |p: V3| (p - leaf.pose.at).dot(leaf.pose.x);
    spots
        .iter()
        .all(|p| leaf.bounds.holds(*p, NEAR) && (*p - shell.pose.at).dot(shell.pose.x).abs() < NEAR)
        && spots.iter().any(|p| high(*p) > NEAR)
}

#[derive(Clone, Copy)]
pub(crate) struct Stub {
    cap: bool,
    area: Box3,
    at: V3,
    way: V3,
}

impl Stub {
    fn holds(&self, line: &Line) -> bool {
        [0.02, 0.5, 0.98].iter().all(|t| {
            let p = line.curve.at(*t);
            (p - self.at).dot(self.way).abs() < NEAR && self.area.holds(p, NEAR)
        })
    }

    fn on(&self, p: V3) -> bool {
        (p - self.at).dot(self.way).abs() < ON && self.area.holds(p, NEAR)
    }
}

fn stubs(body: &Body, toward: V3) -> Vec<Stub> {
    let coves = body
        .leaves
        .iter()
        .filter(|leaf| leaf.fill && leaf.kind == FeatureKind::Round);
    let ends = coves.flat_map(|leaf| {
        let Shape::Extrude { length, .. } = leaf.shape else {
            return Vec::new();
        };
        let (along, out, up) = (leaf.pose.x, leaf.pose.y, leaf.pose.x.cross(leaf.pose.y));
        if along.dot(toward).abs() > NEAR {
            return Vec::new();
        }
        let faces = out.dot(toward).abs() > up.dot(toward).abs();
        let (off, on) = if faces { (out, up) } else { (up, out) };
        [
            (leaf.pose.at, -along),
            (leaf.pose.at + along * length, along),
        ]
        .into_iter()
        .filter(|(at, way)| body.contains(*at + *way * STEP - off * STEP + on * (8.0 * STEP)))
        .map(|(at, way)| Stub {
            cap: false,
            area: leaf.bounds,
            at,
            way,
        })
        .collect()
    });
    let ended = body.leaves.iter().filter(|leaf| leaf.cut && leaf.kind == FeatureKind::Fillet);
    ends.chain(ended.flat_map(|leaf| tips(body, leaf))).collect()
}

fn tips(body: &Body, leaf: &Leaf) -> Vec<Stub> {
    let (outline, ends) = match &leaf.shape {
        Shape::Extrude { outline, length } => (outline, [(0.0, -1.0), (*length, 1.0)]),
        Shape::Turn { outline, sweep } if *sweep < TAU - 1e-6 => (outline, [(0.0, -1.0), (*sweep, 1.0)]),
        Shape::Turn { .. } | Shape::Loft { .. } | Shape::Sweep { .. } | Shape::Shell { .. } => {
            return Vec::new();
        }
    };
    let Some(round) = outline.edges().find_map(|edge| edge.round()) else {
        return Vec::new();
    };
    let (x, y) = round.center;
    let far = |p: &(f64, f64)| (p.0 - x).hypot(p.1 - y);
    let corners = outline.vertices.iter().map(|corner| (corner.x, corner.y));
    let Some(corner) = corners.max_by(|a, b| far(a).total_cmp(&far(b))) else {
        return Vec::new();
    };
    let (dx, dy) = ((corner.0 - x) / far(&corner), (corner.1 - y) / far(&corner));
    let past = |r: f64| (dx.mul_add(r, x), dy.mul_add(r, y));
    let spots = [far(&corner) + 2.0 * STEP, f64::midpoint(far(&corner), round.radius)].map(past);
    let (axis, side) = (leaf.pose.x, leaf.pose.y);
    let up = axis.cross(side);
    let made = ends.map(|(by, sign)| match leaf.shape {
        Shape::Extrude { .. } => {
            let at = leaf.pose.at + axis * by;
            (at, axis * sign, spots.map(|spot| at + side * spot.0 + up * spot.1))
        }
        Shape::Turn { .. } => {
            let (sin, cos) = f64::sin_cos(by);
            let out = side * cos + up * sin;
            let spots = spots.map(|spot| leaf.pose.at + axis * spot.0 + out * spot.1);
            (leaf.pose.at, axis.cross(out) * sign, spots)
        }
        Shape::Loft { .. } | Shape::Sweep { .. } | Shape::Shell { .. } => {
            (leaf.pose.at, axis * sign, [leaf.pose.at; 2])
        }
    });
    let free = |(_, way, spots): &(V3, V3, [V3; 2])| spots.iter().any(|spot| !body.contains(*spot + *way * STEP));
    let found = made.into_iter().filter(free);
    found.map(|(at, way, _)| Stub { cap: true, area: leaf.bounds, at, way }).collect()
}

struct Toe {
    leaf: usize,
    at: V3,
    way: V3,
    area: Box3,
}

impl Toe {
    fn meets(&self, p: V3) -> bool {
        let off = p - self.at;
        self.area.holds(p, NEAR) && (off - self.way * off.dot(self.way)).size() < NEAR
    }
}

fn toes(body: &Body) -> Vec<Toe> {
    let coves = body.leaves.iter().enumerate().filter(|(_, leaf)| soft(leaf));
    let found = coves.filter_map(|(index, leaf)| {
        let Shape::Extrude { outline, .. } = &leaf.shape else {
            return None;
        };
        let corner = outline.vertices.first()?;
        let (way, out) = (leaf.pose.x, leaf.pose.y);
        let at = leaf.pose.at + out * corner.x + way.cross(out) * corner.y;
        Some(Toe { leaf: index, at, way, area: leaf.bounds })
    });
    found.collect()
}

fn wrapped(line: &Line, toes: &[Toe]) -> bool {
    let Curve::Line { a, b } = line.curve else {
        return false;
    };
    let run = (b - a).unit();
    let along = |p: V3| (p - a).dot(run);
    let across = toes.iter().filter(|toe| run.dot(toe.way).abs() < SQUARE);
    let met: Vec<(&Toe, f64)> = across
        .map(|toe| (toe, along(toe.at)))
        .filter(|(toe, at)| toe.meets(a + run * *at))
        .collect();
    let far = along(b);
    met.iter().enumerate().any(|(index, (one, from))| {
        met.iter().skip(index + 1).any(|(two, to)| {
            let inner = (from.min(*to) - NEAR)..=(from.max(*to) + NEAR);
            let held = |p: V3, at: f64| inner.contains(&at) || one.area.holds(p, NEAR) || two.area.holds(p, NEAR);
            let own = [one.leaf, two.leaf].iter().any(|leaf| line.owners.contains(&Some(*leaf)));
            (from - to).abs() > NEAR && (own || held(a, 0.0) && held(b, far))
        })
    })
}

fn rounded(shell: &Leaf) -> bool {
    shell.kind == FeatureKind::Round
}

fn soft(leaf: &Leaf) -> bool {
    leaf.fill && matches!(leaf.kind, FeatureKind::Round)
}

pub(crate) fn melted(leaf: &Leaf) -> bool {
    leaf.fill && leaf.kind == FeatureKind::Blend
}

fn dying(leaf: &Leaf, shell: &Leaf) -> bool {
    leaf.fill && shell.kind == FeatureKind::Blend && matches!(leaf.shape, Shape::Turn { .. })
}

struct Foot {
    low: V3,
    foot: V3,
    way: V3,
    rise: V3,
    r: f64,
}

impl Foot {
    fn start(&self) -> V3 {
        self.foot - self.way * self.r
    }

    fn tail(&self) -> (V3, V3) {
        (self.start(), self.foot)
    }
}

fn foot(leaf: &Leaf, shell: &Leaf, toward: V3) -> Option<Foot> {
    let (up, out) = (leaf.pose.x, shell.pose.x);
    if out.dot(toward).abs() < 0.5 {
        return None;
    }
    let high = |p: V3| (p - leaf.pose.at).dot(up);
    let spots = seams(leaf, shell)
        .into_iter()
        .flat_map(|curve| [curve.at(0.0), curve.at(1.0)]);
    let spots: Vec<V3> = spots.collect();
    let last = *spots
        .iter()
        .max_by(|a, b| high(**a).total_cmp(&high(**b)))?;
    let round = leaf.shape.outline().edges().find_map(|edge| edge.round())?;
    let far = |p: &V3| (*p - last).size();
    let ground = spots.iter().filter(|p| high(**p) < NEAR);
    let low = *ground.max_by(|a, b| far(a).total_cmp(&far(b)))?;
    let rise = (up - out * up.dot(out)).unit();
    let way = rise.cross(out);
    Some(Foot {
        low,
        foot: last - rise * (high(last) / rise.dot(up)),
        way: if way.dot(last - low) < 0.0 { -way } else { way },
        rise,
        r: round.radius,
    })
}

fn runout(leaf: &Leaf, shell: &Leaf, toward: V3) -> Vec<Line> {
    let Some(foot) = foot(leaf, shell, toward) else {
        return Vec::new();
    };
    let (start, r) = (foot.start(), foot.r);
    let arc = Curve::Arc {
        center: start + foot.rise * r,
        u: -foot.rise * r,
        v: foot.way * r,
        sweep: FRAC_PI_2,
    };
    let edge = Curve::Line {
        a: foot.low,
        b: start,
    };
    let long = (start - foot.low).dot(foot.way) > NEAR;
    let lines = long.then_some(edge).into_iter().chain([arc]);
    lines
        .map(|curve| Line {
            curve,
            outline: false,
            kind: Kind::Runout,
            owners: [None; 2],
            tails: Vec::new(),
            caps: Vec::new(),
        })
        .collect()
}

fn sides(leaf: &Leaf, toward: V3) -> Vec<Line> {
    let mut out: Vec<Line> = leaf.edges().into_iter().map(edge).collect();
    if leaf.path.is_empty() {
        return out;
    }
    let round = leaf
        .silhouettes(toward)
        .into_iter()
        .chain(leaf.profile(toward));
    out.extend(round.map(|curve| Line {
        curve,
        outline: true,
        kind: Kind::Plain,
        owners: [None; 2],
        tails: Vec::new(),
        caps: Vec::new(),
    }));
    out.retain(|line| line.curve.length() > NEAR);
    out
}

const fn edge(curve: Curve) -> Line {
    Line {
        curve,
        outline: false,
        kind: Kind::Plain,
        owners: [None; 2],
        tails: Vec::new(),
        caps: Vec::new(),
    }
}

pub(crate) fn straight(points: &[P2]) -> Option<Path2> {
    let first = *points.first()?;
    let far = points
        .iter()
        .copied()
        .max_by(|a, b| first.to(*a).total_cmp(&first.to(*b)))?;
    if first.to(far) < 1e-4 {
        return None;
    }
    let way = first.way(far);
    let side = way.left();
    let off = |p: &P2| P2::new(p.x - first.x, p.y - first.y).dot(side).abs();
    if !points.iter().all(|p| off(p) < 1e-4) {
        return None;
    }
    let along = |p: &P2| P2::new(p.x - first.x, p.y - first.y).dot(way);
    let low = points.iter().map(along).fold(0.0, f64::min);
    let high = points.iter().map(along).fold(0.0, f64::max);
    Some(Path2::Line(first.along(way, low), first.along(way, high)))
}
