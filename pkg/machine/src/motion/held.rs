use std::f64::consts::TAU;

use arc_kernel::solid::{Body, Leaf, Shape, V3};

use crate::fit::limits_um;
use crate::model::{Design, Node};
use crate::roll::{Role, named, role, rolls};

const SAME: f64 = 1e-3;
const LEAST: f64 = 0.5;

struct Round {
    node: usize,
    at: V3,
    axis: V3,
    radius: f64,
    long: f64,
    outer: bool,
    tight: bool,
    role: Option<Role>,
}

pub(super) struct Held {
    names: Vec<String>,
    homes: Vec<usize>,
    groups: Vec<usize>,
    still: Vec<bool>,
    rings: Vec<(usize, V3, V3)>,
}

fn tight(node: Option<&Node>, radius: f64) -> bool {
    let size = node.and_then(|node| node.fact("d")?.number());
    size.is_some_and(|size| {
        let limits = size.fit.as_deref().and_then(|fit| limits_um(size.base, fit));
        (size.base / 2.0 - radius).abs() < SAME && limits.is_some_and(|(_, lower)| lower > 0.0)
    })
}

fn rounds(design: &Design, leaf: &Leaf, node: usize, role: Option<Role>, out: &mut Vec<Round>) {
    let Shape::Turn { outline, sweep } = &leaf.shape else {
        return;
    };
    if *sweep < TAU - 1e-9 {
        return;
    }
    for edge in outline.edges().filter(|edge| edge.bulge.abs() < 1e-9) {
        let ((x0, radius), (x1, end)) = (edge.a, edge.b);
        let long = (x1 - x0).abs();
        if (radius - end).abs() > 1e-9 || long < LEAST || radius < LEAST {
            continue;
        }
        let middle = f64::midpoint(x0, x1);
        let outer = outline.contains(middle, radius - SAME) != leaf.cut;
        out.push(Round {
            node,
            at: leaf.pose.apply(V3::X * middle),
            axis: leaf.pose.x,
            radius,
            long,
            outer,
            tight: outer && tight(design.at(&leaf.path), radius),
            role,
        });
    }
}

fn touch(inner: &Round, outer: &Round) -> bool {
    let gap = outer.at - inner.at;
    let along = gap.dot(inner.axis);
    inner.node != outer.node
        && (inner.radius - outer.radius).abs() < SAME
        && inner.axis.cross(outer.axis).size() < 1e-6
        && (gap - inner.axis * along).size() < SAME
        && f64::midpoint(inner.long, outer.long) - along.abs() > LEAST
}

impl Held {
    pub(super) fn read(design: &Design, bodies: &[Body]) -> Self {
        let mut held = Self {
            names: Vec::new(),
            homes: Vec::new(),
            groups: Vec::new(),
            still: Vec::new(),
            rings: Vec::new(),
        };
        let mut found = Vec::new();
        for body in bodies {
            held.homes.push(held.names.len());
            let split = rolls(design, body);
            if !split {
                held.names.push(body.path.clone());
            }
            for leaf in &body.leaves {
                let own = split.then(|| role(design, leaf));
                if own.is_some_and(|own| matches!(own, Role::Rolling | Role::Cage)) {
                    continue;
                }
                if split {
                    held.names.push(named(body, leaf));
                }
                rounds(design, leaf, held.names.len() - 1, own, &mut found);
            }
        }
        held.groups = (0..held.names.len()).collect();
        held.still = vec![false; held.names.len()];
        for ring in found.iter().filter(|one| one.role == Some(Role::Inner) && !one.outer) {
            held.rings.push((ring.node, ring.at, ring.axis));
        }
        let mut still = Vec::new();
        for inner in found.iter().filter(|one| !one.outer) {
            for outer in found.iter().filter(|one| one.outer && touch(inner, one)) {
                if outer.role == Some(Role::Outer) {
                    still.extend([inner.node, outer.node]);
                } else if outer.tight || inner.role == Some(Role::Inner) {
                    held.join(inner.node, outer.node);
                }
            }
        }
        for node in still {
            if let Some(slot) = held.still.get_mut(node) {
                *slot = true;
            }
        }
        held
    }

    fn join(&mut self, a: usize, b: usize) {
        let (from, to) = (self.of(b), self.of(a));
        for group in self.groups.iter_mut().filter(|group| **group == from) {
            *group = to;
        }
    }

    fn of(&self, node: usize) -> usize {
        self.groups.get(node).copied().unwrap_or(node)
    }

    pub(super) fn group(&self, body: usize) -> usize {
        self.of(self.homes.get(body).copied().unwrap_or(body))
    }

    pub(super) fn rings(&self) -> impl Iterator<Item = (usize, V3, V3)> + '_ {
        self.rings.iter().map(|(node, at, axis)| (self.of(*node), *at, *axis))
    }

    pub(super) fn stands(&self, group: usize) -> bool {
        let mut own = self.groups.iter().zip(&self.still);
        own.any(|(known, still)| *known == group && *still)
    }

    fn pick(&self, keep: impl Fn(usize, bool) -> bool) -> Vec<String> {
        let every = self.names.iter().zip(&self.groups).zip(&self.still);
        every
            .filter(|((_, group), still)| keep(**group, **still))
            .map(|((name, _), _)| name.clone())
            .collect()
    }

    pub(super) fn names(&self, group: usize) -> Vec<String> {
        self.pick(|known, _| known == group)
    }

    pub(super) fn standing(&self) -> Vec<String> {
        self.pick(|_, still| still)
    }

    pub(super) fn unsaid(&self, moves: &[usize]) -> Vec<String> {
        self.pick(|group, still| !still && !moves.contains(&group))
    }
}
