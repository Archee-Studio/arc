use arc_solid::{Body, Box3, Curve, Leaf, V3, seams};

use super::Plane;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Plain,
    Fine,
    Tooth,
    Bore,
}

pub(super) struct Line {
    pub(super) curve: Curve,
    pub(super) outline: bool,
    pub(super) kind: Kind,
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

pub(super) fn curves(
    body: &Body,
    body_shells: &[Vec<Leaf>],
    index: usize,
    toward: V3,
    only: Option<&Plane>,
) -> (Vec<Line>, usize) {
    let mut out = Vec::new();
    let mut side_count = 0_usize;
    if let Some(leaf) = body.leaves.get(index) {
        let edges = leaf.edges();
        side_count += edges.len();
        out.extend(edges.into_iter().map(edge));
        if !leaf.path.is_empty() {
            let end_on = leaf.fill.then(|| leaf.profile(toward));
            let sils = leaf.silhouettes(toward);
            side_count += sils.len();
            out.extend(
                sils.into_iter()
                    .chain(end_on.into_iter().flatten())
                    .map(|curve| Line {
                        curve,
                        outline: true,
                        kind: Kind::Plain,
                    }),
            );
        } else {
            side_count += leaf.silhouettes(toward).len();
        }
        let kept =
            |other: &Leaf| only.is_none_or(|plane| reaches(plane, (&leaf.bounds, &other.bounds)));
        let shells = body_shells.get(index).map_or(&[][..], Vec::as_slice);
        for (at, shell) in shells.iter().enumerate() {
            out.extend(shell.edges().into_iter().map(edge));
            out.extend(seams(leaf, shell).into_iter().map(edge));
            let rest = shells.iter().skip(at + 1);
            out.extend(rest.flat_map(|other| seams(shell, other)).map(edge));
        }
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

const fn edge(curve: Curve) -> Line {
    Line {
        curve,
        outline: false,
        kind: Kind::Plain,
    }
}
