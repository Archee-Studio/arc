use arc_kernel::solid::{Body, Curve, Leaf, Shape, V3};

const STRICT: f64 = 0.02;
const HOLLOW: f64 = 1.0;

pub(crate) struct Mesh<'a> {
    pub(crate) other: &'a str,
    pub(crate) behind: bool,
}

pub(crate) struct Teeth<'a> {
    leaves: Vec<(&'a str, &'a Leaf)>,
    wheels: Vec<&'a str>,
    toward: V3,
}

impl<'a> Teeth<'a> {
    pub(crate) fn new(bodies: &'a [Body], plain: &[String], toward: V3) -> Self {
        let bare = |leaf: &&Leaf| !leaf.cut && plain.contains(&leaf.path);
        let leaves = bodies.iter().flat_map(|body| {
            let found = body.leaves.iter().filter(bare);
            found.map(move |leaf| (body.path.as_str(), leaf))
        });
        let mut leaves: Vec<(&str, &Leaf)> = leaves.collect();
        let size = |leaf: &Leaf| leaf.bounds.size().size();
        leaves.sort_by(|a, b| size(a.1).total_cmp(&size(b.1)));
        let seen = |(_, leaf): &&(&str, &Leaf)| end_on(leaf, toward) && throated(leaf);
        let wheels = leaves.iter().filter(seen);
        let wheels = wheels.map(|(body, _)| body.rsplit_once('.').map_or(*body, |(whole, _)| whole));
        let wheels = wheels.collect();
        Self {
            leaves,
            wheels,
            toward,
        }
    }

    pub(crate) fn bare_wheel(&self, body: &str, leaf: &Leaf, curve: &Curve) -> bool {
        let Curve::Arc { u, v, .. } = curve else {
            return false;
        };
        let round = u.cross(*v).unit().dot(self.toward).abs() > 1.0 - 1e-6;
        let held = |whole: &&str| body.strip_prefix(*whole).is_some_and(|rest| rest.starts_with('.'));
        let edge = || throated(leaf) && u.size() < widest(leaf) - STRICT;
        round && self.wheels.iter().any(held) && (!self.owns(&leaf.path) || edge())
    }

    pub(crate) fn owns(&self, path: &str) -> bool {
        self.leaves.iter().any(|(_, leaf)| leaf.path == path)
    }

    pub(crate) fn mesh(&self, path: &str, p: V3) -> Option<Mesh<'a>> {
        let own = self.leaves.iter().position(|(body, _)| *body == path);
        let meets = |(_, (body, leaf)): &(usize, &(&str, &Leaf))| *body != path && inside(leaf, p);
        let (index, (other, _)) = self.leaves.iter().enumerate().find(meets)?;
        Some(Mesh {
            other,
            behind: own.is_some_and(|own| index < own),
        })
    }
}

fn inside(leaf: &Leaf, p: V3) -> bool {
    leaf.contains(p)
        && [V3::X, V3::Y, V3::Z]
            .into_iter()
            .all(|way| leaf.contains(p + way * STRICT) && leaf.contains(p - way * STRICT))
}

fn end_on(leaf: &Leaf, toward: V3) -> bool {
    leaf.pose.x.unit().dot(toward).abs() > 1.0 - 1e-6
}

fn widest(leaf: &Leaf) -> f64 {
    match &leaf.shape {
        Shape::Turn { outline, .. } => outline.bounds().1.1,
        _ => 0.0,
    }
}

fn throated(leaf: &Leaf) -> bool {
    let Shape::Turn { outline, .. } = &leaf.shape else {
        return false;
    };
    outline.edges().any(|edge| {
        let (dx, dy) = (edge.b.0 - edge.a.0, edge.b.1 - edge.a.1);
        let sag = edge.bulge * dx.hypot(dy) / 2.0;
        let middle = f64::midpoint(edge.a.1, edge.b.1) - sag * dx / dx.hypot(dy).max(1e-12);
        edge.bulge.abs() > 1e-6 && middle < edge.a.1.min(edge.b.1) - HOLLOW
    })
}
