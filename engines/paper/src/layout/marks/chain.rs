use std::cmp::Ordering;

use crate::lower::{Node, Value};
use arc_kernel::solid::{Body, Box3, Leaf, Pose, Shape, V3};

use crate::layout::marks::measure::{Base, FACES, Role, Size};
use crate::layout::marks::say::Written;
use crate::layout::marks::unplaced::{ringed, round};

const SAME: f64 = 1e-3;
const WAYS: [V3; 3] = [V3::X, V3::Y, V3::Z];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Rank {
    Round,
    Stated,
    Fixed,
    Whole,
    Typed,
    Worked,
    Shape,
    Row,
    Given,
    Named,
    Pitch,
    Edge,
    Datum,
    Last,
}

#[derive(Clone, Copy, Debug)]
struct Spot {
    at: f64,
    axis: Option<usize>,
}

const fn face(at: f64) -> Spot {
    Spot { at, axis: None }
}

fn centre(at: f64, leaf: &Leaf) -> Spot {
    let along = |way: &V3| way.dot(leaf.pose.x).abs() > 0.5;
    Spot {
        at,
        axis: WAYS.iter().position(along),
    }
}

impl Spot {
    fn meets(self, other: Self) -> bool {
        close(self.at, other.at) && self.axis == other.axis
    }
}

struct Link {
    ends: (Spot, Spot),
    rank: Rank,
    size: Option<Size>,
}

impl Link {
    fn long(&self) -> f64 {
        (self.ends.1.at - self.ends.0.at).abs()
    }

    fn order(&self, other: &Self) -> Ordering {
        let long = self.long().total_cmp(&other.long());
        let low = self.ends.0.at.min(self.ends.1.at);
        let other_low = other.ends.0.at.min(other.ends.1.at);
        self.rank
            .cmp(&other.rank)
            .then(long)
            .then(low.total_cmp(&other_low))
    }
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < SAME
}

#[derive(Default)]
struct Nets(Vec<Vec<Spot>>);

impl Nets {
    fn join(&mut self, (a, b): (Spot, Spot)) -> bool {
        let on = |net: &Vec<Spot>, at: Spot| net.iter().any(|known| known.meets(at));
        if a.meets(b) || self.0.iter().any(|net| on(net, a) && on(net, b)) {
            return false;
        }
        let met = self.0.extract_if(.., |net| on(net, a) || on(net, b));
        let mut whole: Vec<Spot> = met.flatten().collect();
        whole.extend([a, b]);
        self.0.push(whole);
        true
    }
}

fn hidden(root: &Node) -> Vec<&str> {
    let off = |node: &&Node| node.hint("cad", "dims").and_then(Value::flag) == Some(false);
    let found = root.walk().filter(off).map(|node| node.path.as_str());
    found.collect()
}

fn under(path: &str, host: &str) -> bool {
    path.strip_prefix(host)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
}

fn level(leaf: &Leaf) -> bool {
    let along = |axis: V3| WAYS.iter().any(|way| way.dot(axis).abs() > 1.0 - 1e-9);
    along(leaf.pose.x) && (along(leaf.pose.y) || round(leaf))
}

fn boxed(leaf: &Leaf) -> bool {
    matches!(&leaf.shape, Shape::Extrude { outline, .. }
        if outline.edges().all(|edge| edge.round().is_none()))
}

fn built(body: &Body) -> bool {
    let big = |leaf: &&Leaf| {
        let size = leaf.bounds.size();
        size.x * size.y * size.z
    };
    let solid = body.leaves.iter().filter(|leaf| !leaf.cut);
    let main = solid.max_by(|a, b| big(a).total_cmp(&big(b)));
    main.is_some_and(|leaf| matches!(leaf.shape, Shape::Extrude { .. }))
}

fn plain(leaf: &Leaf) -> bool {
    let Shape::Extrude { outline, .. } = &leaf.shape else {
        return false;
    };
    let straight = |a: (f64, f64), b: (f64, f64)| close(a.0, b.0) || close(a.1, b.1);
    boxed(leaf)
        && outline.edges().count() == 4
        && outline
            .edges()
            .all(|edge| straight(edge.at(0.0), edge.at(1.0)))
}

fn heart(leaf: &Leaf) -> V3 {
    let Shape::Extrude { outline, length } = &leaf.shape else {
        return leaf.bounds.middle();
    };
    let (mut u, mut v, mut count) = (0.0, 0.0, 0.0);
    for edge in outline.edges() {
        let at = edge.at(0.5);
        (u, v, count) = (u + at.0, v + at.1, count + 1.0);
    }
    leaf.pose.apply(V3::new(length / 2.0, u / count, v / count))
}

fn seen(body: &Body, leaf: &Leaf) -> [u8; 6] {
    let middle = heart(leaf);
    let (low, high) = (middle - leaf.bounds.low, leaf.bounds.high - middle);
    FACES.map(|way| {
        let end = low.dot(way).min(0.0).abs() + high.dot(way).max(0.0);
        let end_on = leaf.pose.x.dot(way).abs() > 0.5;
        let spans = body.spans(middle, way);
        if !spans.iter().all(|span| span.1 < end + SAME) {
            0
        } else if end_on && !plain(leaf) {
            2
        } else {
            u8::from(end_on || !leaf.cut)
        }
    })
}

struct Axis<'c> {
    way: V3,
    ends: (f64, f64),
    reach: Box3,
    written: &'c Written,
    sizes: &'c [f64],
    asked: &'c [(&'c str, f64)],
    body: &'c Body,
}

impl Axis<'_> {
    fn clamp(&self, at: f64) -> f64 {
        at.max(self.ends.0).min(self.ends.1)
    }

    fn span(&self, (from, to): (f64, f64), around: Box3, seen: [u8; 6]) -> Size {
        let spot = around.low - self.way * around.low.dot(self.way);
        let value = (to - from).abs();
        Size::Span {
            a: spot + self.way * from.min(to),
            b: spot + self.way * from.max(to),
            around,
            label: self.written.length(value),
            value,
            cut: false,
            base: Base {
                seen,
                ..Base::default()
            },
        }
    }

    fn place(&self, at: Spot, from: Spot, leaf: &Leaf, rank: Rank) -> Link {
        let long = (at.at - from.at).abs();
        let sized = self.sizes.iter().any(|size| close(*size, long));
        let mut asked = self.asked.iter();
        let rank = if rank == Rank::Row {
            rank
        } else if asked.any(|(path, size)| under(&leaf.path, path) && close(*size, long)) {
            Rank::Given
        } else if !sized && self.written.typed(long) {
            Rank::Named
        } else {
            rank
        };
        let mut size = self.span((from.at, at.at), leaf.bounds, seen(self.body, leaf));
        if let Size::Span { base, .. } = &mut size {
            let (low, high) = if from.at < at.at {
                (from, at)
            } else {
                (at, from)
            };
            base.centres = (low.axis.is_some(), high.axis.is_some());
        }
        Link {
            ends: (from, at),
            rank,
            size: Some(size),
        }
    }

    fn edges(&self, at: Spot, leaf: &Leaf, out: &mut Vec<Link>) {
        for from in [self.ends.0, self.ends.1] {
            if close(from, at.at) {
                out.push(Link {
                    ends: (face(from), at),
                    rank: Rank::Round,
                    size: None,
                });
                continue;
            }
            out.push(self.place(at, face(from), leaf, Rank::Edge));
        }
    }

    fn own(&self, mut size: Size, leaves: &[&Leaf], out: &mut Vec<Link>) {
        let Size::Span {
            a,
            b,
            label,
            value,
            around,
            base,
            ..
        } = &mut size
        else {
            return;
        };
        let same = |leaf: &&&Leaf| {
            let (low, high) = (leaf.bounds.low - around.low, leaf.bounds.high - around.high);
            low.size() < SAME && high.size() < SAME
        };
        if let Some(leaf) = leaves.iter().find(same) {
            base.seen = seen(self.body, leaf);
        }
        let (from, to) = (a.dot(self.way), b.dot(self.way));
        let beyond = !close(self.clamp(from), from) || !close(self.clamp(to), to);
        if beyond {
            return;
        }
        let rank = if *label != self.written.length(*value) {
            Rank::Fixed
        } else if self.written.typed(*value) {
            Rank::Typed
        } else {
            Rank::Worked
        };
        out.push(Link {
            ends: (face(from), face(to)),
            rank,
            size: Some(size),
        });
    }

    fn whole(&self, leaves: &[&Leaf], out: &mut Vec<Link>) {
        let (low, high) = self.ends;
        let flat = |at: f64| {
            leaves.iter().any(|leaf| {
                let along = leaf.pose.x.dot(self.way).abs() > 0.5;
                let (a, b) = (
                    leaf.bounds.low.dot(self.way),
                    leaf.bounds.high.dot(self.way),
                );
                !leaf.cut && (along || boxed(leaf)) && (close(a, at) || close(b, at))
            })
        };
        out.push(Link {
            ends: (face(low), face(high)),
            rank: if flat(low) && flat(high) {
                Rank::Whole
            } else {
                Rank::Last
            },
            size: Some(self.span(self.ends, self.reach, [0; 6])),
        });
    }

    fn leaf(&self, leaf: &Leaf, faces: &mut Vec<f64>, out: &mut Vec<Link>) {
        let across = leaf.pose.x.dot(self.way).abs() < 0.5;
        let (low, high) = (
            leaf.bounds.low.dot(self.way),
            leaf.bounds.high.dot(self.way),
        );
        let free = |ends: (Spot, Spot), rank: Rank| Link {
            ends,
            rank,
            size: None,
        };
        if matches!(leaf.shape, Shape::Turn { .. }) {
            if across {
                let at = centre(leaf.pose.at.dot(self.way), leaf);
                self.edges(at, leaf, out);
                if !leaf.cut {
                    out.push(free((face(low), at), Rank::Round));
                    out.push(free((at, face(high)), Rank::Round));
                }
            }
            return;
        }
        let ends = (self.clamp(low), self.clamp(high));
        if leaf.cut && !close(ends.0, low) && !close(ends.1, high) {
            return;
        }
        for at in [ends.0, ends.1] {
            faces.push(at);
            self.edges(face(at), leaf, out);
        }
        if !leaf.cut || (close(ends.0, low) && close(ends.1, high)) {
            out.push(free((face(ends.0), face(ends.1)), Rank::Shape));
        }
    }

    fn pitches(&self, leaves: &[&Leaf], out: &mut Vec<Link>) {
        let mut paths: Vec<&str> = leaves.iter().map(|leaf| leaf.path.as_str()).collect();
        paths.dedup();
        for path in paths {
            let twins = leaves.iter().filter(|leaf| leaf.path == path);
            let across = |leaf: &&&Leaf| leaf.pose.x.dot(self.way).abs() < 0.5 && round(leaf);
            let mut twins: Vec<&&Leaf> = twins.filter(across).collect();
            let at = |leaf: &Leaf| leaf.pose.at.dot(self.way);
            twins.sort_by(|a, b| at(a).total_cmp(&at(b)));
            twins.dedup_by(|a, b| close(at(a), at(b)));
            let steps = twins.windows(2).filter_map(|pair| match pair {
                [a, b] => Some(at(b) - at(a)),
                _ => None,
            });
            let steps: Vec<f64> = steps.collect();
            let even = steps.len() > 1
                && steps
                    .windows(2)
                    .all(|pair| matches!(pair, [a, b] if close(*a, *b)));
            let rank = if even { Rank::Row } else { Rank::Pitch };
            for pair in twins.windows(2) {
                let [a, b] = pair else { continue };
                let mut link = self.place(centre(at(b), b), centre(at(a), a), b, rank);
                if let Some(Size::Span { around, .. }) = &mut link.size {
                    *around = around.joined(&a.bounds);
                }
                out.push(link);
            }
        }
    }
}

fn evens(node: &Node, pose: &Pose, out: &mut Vec<(String, V3, V3)>) {
    for child in &node.nodes {
        let own = child.evens.iter();
        let own = own.map(|even| (pose.apply(even.from), pose.apply(even.to)));
        out.extend(own.map(|(from, to)| (child.path.clone(), from, to)));
        for inner in &child.poses {
            evens(child, &pose.then(inner), out);
        }
    }
}

fn nearest(spots: &[(Spot, &Leaf)], at: f64, near: V3) -> Option<(Spot, Leaf)> {
    let off = |leaf: &Leaf| (leaf.bounds.middle() - near).size();
    let here = spots.iter().filter(|(spot, _)| close(spot.at, at));
    let found = here.min_by(|a, b| off(a.1).total_cmp(&off(b.1)));
    found.map(|(spot, leaf)| (*spot, (*leaf).clone()))
}

fn runs(size: &Size, way: V3) -> bool {
    let Size::Span { a, b, base, .. } = size else {
        return false;
    };
    let by = *b - *a;
    base.role != Role::Ring && (by.dot(way).abs() - by.size()).abs() < 1e-6
}

pub(crate) fn chain(
    root: &Node,
    body: &Body,
    reach: &Box3,
    sizes: &[Size],
    written: &Written,
) -> Option<Vec<Size>> {
    if !built(body) {
        return None;
    }
    let hidden = hidden(root);
    let told = |leaf: &&Leaf| {
        let quiet = hidden.iter().any(|host| under(&leaf.path, host));
        !quiet && !leaf.fill && level(leaf) && !ringed(leaf, sizes)
    };
    let leaves: Vec<&Leaf> = body.leaves.iter().filter(told).collect();
    let own = sizes.iter().filter_map(|size| match size {
        Size::Span { value, base, .. } if base.role == Role::Own => Some(*value),
        _ => None,
    });
    let own: Vec<f64> = own.collect();
    let asked = root.walk().flat_map(|node| {
        let typed = node.shifts.iter().filter(|shift| !shift.size.worked);
        typed.map(|shift| (node.path.as_str(), shift.size.base.abs()))
    });
    let asked: Vec<(&str, f64)> = asked.collect();
    let mut even = Vec::new();
    evens(root, &Pose::default(), &mut even);
    let mut rest = sizes.to_vec();
    let mut out = Vec::new();
    for way in WAYS {
        let (along, others): (Vec<Size>, Vec<Size>) =
            rest.into_iter().partition(|size| runs(size, way));
        rest = others;
        let axis = Axis {
            way,
            ends: (reach.low.dot(way), reach.high.dot(way)),
            reach: *reach,
            written,
            sizes: &own,
            asked: &asked,
            body,
        };
        let (mut links, mut faces) = (Vec::new(), vec![axis.ends.0, axis.ends.1]);
        axis.whole(&leaves, &mut links);
        for leaf in &leaves {
            axis.leaf(leaf, &mut faces, &mut links);
        }
        axis.pitches(&leaves, &mut links);
        let holes = leaves.iter().filter(|leaf| round(leaf));
        let across = holes.filter(|leaf| leaf.pose.x.dot(way).abs() < 0.5);
        let across = across.map(|leaf| (centre(leaf.pose.at.dot(way), leaf), *leaf));
        let blocks = leaves.iter().filter(|leaf| !round(leaf)).flat_map(|leaf| {
            let ends = [leaf.bounds.low, leaf.bounds.high];
            ends.map(|end| (face(end.dot(way)), *leaf))
        });
        let spots: Vec<(Spot, &Leaf)> = across.chain(blocks).collect();
        for (path, from, to) in &even {
            let (from, to) = (from.dot(way), to.dot(way));
            let own = spots.iter().filter(|(_, leaf)| under(&leaf.path, path));
            for (spot, _) in own.filter(|(spot, _)| close(spot.at, to)) {
                if !close(from, to) {
                    links.push(Link {
                        ends: (face(from), *spot),
                        rank: Rank::Round,
                        size: None,
                    });
                }
            }
        }
        for size in along {
            let Size::Span {
                a,
                b,
                base,
                value,
                label,
                ..
            } = &size
            else {
                continue;
            };
            let (from, to) = (a.dot(way), b.dot(way));
            if base.role == Role::Own {
                axis.own(size, &leaves, &mut links);
                continue;
            }
            if base.stated {
                let Some((spot, leaf)) = nearest(&spots, to, *b) else {
                    continue;
                };
                let start = nearest(&spots, from, *a).filter(|_| base.centres.0);
                let start = start.map_or_else(|| face(from), |(spot, _)| spot);
                let mut link = axis.place(spot, start, &leaf, Rank::Stated);
                link.rank = Rank::Stated;
                if let Some(Size::Span { label: own, .. }) = &mut link.size {
                    own.clone_from(label);
                }
                links.push(link);
                continue;
            }
            if !faces.iter().any(|known| close(*known, from)) {
                continue;
            }
            for (spot, leaf) in spots.iter().filter(|(spot, _)| close(spot.at, to)) {
                let mut link = axis.place(*spot, face(from), leaf, Rank::Datum);
                if *label != written.length(*value) {
                    link.rank = Rank::Fixed;
                    if let Some(Size::Span { label: own, .. }) = &mut link.size {
                        own.clone_from(label);
                    }
                }
                links.push(link);
            }
        }
        links.sort_by(Link::order);
        let mut nets = Nets::default();
        for link in links {
            if nets.join(link.ends)
                && let Some(size) = link.size
            {
                out.push(size);
            }
        }
    }
    rest.extend(out);
    Some(rest)
}
