use arc_kernel::solid::{Body, Box3, Curve, Leaf, V3, seams};

pub(crate) use crate::ink::flat::{P2, Path2};
use crate::project::view::sight::Plane;
use crate::project::view::sight::ring::NEAR;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Plain,
    Fine,
    Tooth,
    Bore,
}

pub(crate) struct Line {
    pub(crate) curve: Curve,
    pub(crate) outline: bool,
    pub(crate) kind: Kind,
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
    if let Some(leaf) = body.leaves.get(index) {
        let shells = body_shells.get(index).map_or(&[][..], Vec::as_slice);
        out.extend(sides(leaf, toward));
        let (own, spared): (Vec<_>, Vec<_>) =
            shells.iter().partition(|shell| shell.path == leaf.path);
        for shell in own {
            out.extend(sides(shell, toward));
            out.extend(seams(leaf, shell).into_iter().map(edge));
        }
        side_count = out.len();
        for shell in spared {
            out.extend(seams(leaf, shell).into_iter().map(edge));
        }
        for (at, shell) in shells.iter().enumerate() {
            let rest = shells.iter().skip(at + 1);
            out.extend(rest.flat_map(|other| seams(shell, other)).map(edge));
        }
        let kept =
            |other: &Leaf| only.is_none_or(|plane| reaches(plane, (&leaf.bounds, &other.bounds)));
        for (other_idx, other) in body.leaves.iter().enumerate().skip(index + 1) {
            if !kept(other) {
                continue;
            }
            out.extend(seams(leaf, other).into_iter().map(edge));
            for shell in shells {
                out.extend(seams(shell, other).into_iter().map(edge));
            }
            let other_shells = body_shells.get(other_idx).map_or(&[][..], Vec::as_slice);
            for shell in other_shells {
                out.extend(seams(leaf, shell).into_iter().map(edge));
                let both = shells.iter().flat_map(|own| seams(own, shell));
                out.extend(both.map(edge));
            }
        }
    }
    (out, side_count)
}

fn sides(leaf: &Leaf, toward: V3) -> Vec<Line> {
    let mut out: Vec<Line> = leaf.edges().into_iter().map(edge).collect();
    if leaf.path.is_empty() {
        return out;
    }
    let round = leaf.silhouettes(toward).into_iter().chain(leaf.profile(toward));
    out.extend(round.map(|curve| Line {
        curve,
        outline: true,
        kind: Kind::Plain,
    }));
    out.retain(|line| line.curve.length() > NEAR);
    out
}

const fn edge(curve: Curve) -> Line {
    Line {
        curve,
        outline: false,
        kind: Kind::Plain,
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
