use std::sync::Arc;

use crate::lower::Node;
use arc_kernel::solid::{Body, Pose, Shape, V3};

pub(crate) use crate::ink::flat::{P2, Path2};
use crate::project::part::rolling;
use crate::project::view::camera::Camera;
use crate::project::view::lines::{Center, Rings, bores};

const TICK: f64 = 2.0;

pub(crate) struct Axis {
    pub(crate) who: Arc<str>,
    pub(crate) path: Path2,
    solid: bool,
    size: f64,
    reach: f64,
}

impl Axis {
    pub(crate) const fn weight(&self) -> (bool, f64) {
        (self.solid, self.size)
    }

    pub(crate) fn end_on(&self, scale: f64) -> Option<(P2, f64)> {
        match self.path {
            Path2::Line(a, b) if a.to(b) < 1e-6 => Some((a, self.reach * scale + TICK)),
            _ => None,
        }
    }
}

pub(crate) fn axes(root: &Node, bodies: &[Body], camera: &Camera) -> Vec<Axis> {
    let mut out = Vec::new();
    for body in bodies {
        let who: Arc<str> = body.path.as_str().into();
        for leaf in body.leaves.iter().filter(|leaf| !leaf.fill) {
            let Shape::Turn { outline, sweep } = &leaf.shape else {
                continue;
            };
            if *sweep < std::f64::consts::TAU {
                continue;
            }
            let (low, high) = outline.bounds();
            let a = leaf.pose.apply(V3::X * low.0);
            let b = leaf.pose.apply(V3::X * high.0);
            out.push(Axis {
                who: Arc::clone(&who),
                path: Path2::Line(camera.flat(a), camera.flat(b)),
                solid: !leaf.cut,
                size: (b - a).size(),
                reach: high.1,
            });
        }
    }
    for roll in rolling::read(root) {
        let found = roll.owner(bodies).zip(roll.hearts(camera.toward));
        for (body, heart) in found
            .into_iter()
            .flat_map(|(body, all)| all.map(|p| (body, p)))
        {
            let at = camera.flat(heart);
            out.push(Axis {
                who: body.path.as_str().into(),
                path: Path2::Line(at, at),
                solid: false,
                size: 0.0,
                reach: 0.0,
            });
        }
    }
    for body in bodies {
        let cuts = body.leaves.iter().filter(|leaf| leaf.cut);
        for (hit, radius) in cuts.filter_map(|cut| bores::entry(body, cut, camera)) {
            let at = camera.flat(hit);
            out.push(Axis {
                who: body.path.as_str().into(),
                path: Path2::Line(at, at),
                solid: false,
                size: 0.0,
                reach: radius,
            });
        }
    }
    let rings = Rings::new(bodies, camera);
    out.extend(rings.bolted().into_iter().map(|(body, path)| Axis {
        who: body.path.as_str().into(),
        size: path.length(),
        path,
        solid: false,
        reach: 0.0,
    }));
    rounds(root, &Pose::default(), (bodies, &rings), &mut out);
    out
}

fn rounds(node: &Node, pose: &Pose, (bodies, rings): (&[Body], &Rings<'_>), out: &mut Vec<Axis>) {
    let inside = |body: &&Body| {
        let rest = body.path.strip_prefix(node.path.as_str());
        rest.is_some_and(|rest| rest.is_empty() || rest.starts_with(['.', '#']))
    };
    let mut own = bodies.iter().filter(inside);
    if let (Some(body), None) = (own.next(), own.next()) {
        let found = rings.of(node, pose);
        let who: Arc<str> = body.path.as_str().into();
        out.extend(found.into_iter().filter_map(|center| match center {
            Center::Path(path) => Some(Axis {
                who: Arc::clone(&who),
                size: path.length(),
                reach: 0.0,
                path,
                solid: true,
            }),
            _ => None,
        }));
        return;
    }
    for child in &node.nodes {
        for inner in &child.poses {
            rounds(child, &pose.then(inner), (bodies, rings), out);
        }
    }
}
