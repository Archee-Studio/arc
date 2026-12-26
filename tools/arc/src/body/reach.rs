mod tool;

use std::collections::BTreeSet;

use arc_cad::{Thread, threads};
use arc_design::{Design, Node, Value};
use arc_solid::{Body, Leaf, Outline, Shape, V3, touch};

use crate::Cause;
use crate::Problem;
use crate::body::seat::size;
use crate::body::twice::gives;
use crate::gap::unchecked::{Skip, Unchecked, skip};
use crate::show::steps::{Set, Yard};
use tool::{Grip, Own, Room, Tools};

const TOUCH: f64 = 0.2;
const SIDES: usize = 6;
const PIECES: usize = 3;
const EVEN: f64 = 0.01;
const BEYOND: f64 = 0.3;

struct Turned<'b> {
    body: usize,
    own: &'b str,
    grip: Option<Grip>,
    ends: Vec<Room>,
    axis: (V3, V3),
}

impl Turned<'_> {
    fn mates(&self, other: &Self) -> bool {
        let ((at, way), (from, along)) = (self.axis, other.axis);
        let away = from - at;
        way.cross(along).size() < 1e-6 && (away - way * away.dot(way)).size() < TOUCH
    }
}

fn part(body: &Body) -> &str {
    body.path.split('#').next().unwrap_or("")
}

fn hexagon(outline: &Outline) -> Option<f64> {
    let corners: Vec<(f64, f64)> = outline.vertices.iter().map(|v| (v.x, v.y)).collect();
    if corners.len() != SIDES || outline.vertices.iter().any(|v| v.bulge.abs() > 1e-9) {
        return None;
    }
    let (x, y) = corners
        .iter()
        .fold((0.0, 0.0), |(x, y), (a, b)| (x + a / 6.0, y + b / 6.0));
    let far: Vec<f64> = corners.iter().map(|(a, b)| (a - x).hypot(b - y)).collect();
    let first = *far.first()?;
    let edges = outline.edges().map(|edge| edge.length());
    let even = far.iter().copied().chain(edges);
    even.into_iter()
        .all(|one| (one - first).abs() < EVEN * first)
        .then_some(first * 3.0_f64.sqrt())
}

fn head(leaf: &Leaf, body: &Body) -> Option<(Grip, Vec<Room>)> {
    let Shape::Extrude { outline, length } = &leaf.shape else {
        return None;
    };
    let across = hexagon(outline)?;
    let ((y0, z0), (y1, z1)) = outline.bounds();
    let (y, z) = (f64::midpoint(y0, y1), f64::midpoint(z0, z1));
    let ends = [(0.0, -V3::X), (*length, V3::X)].map(|(x, way)| {
        let at = leaf.pose.apply(V3::new(x, y, z));
        (at, leaf.pose.turn(way))
    });
    let open = |(at, way): &(V3, V3)| !body.contains(*at + *way * BEYOND);
    let ends = ends.into_iter().filter(open).map(|(at, way)| Room {
        at,
        way,
        tall: *length,
    });
    let grip = if leaf.cut {
        Grip::Inside(across)
    } else {
        Grip::Outside(across)
    };
    Some((grip, ends.collect()))
}

fn turned<'b>(design: &Design, body: usize, one: &'b Body, known: &[Thread]) -> Option<Turned<'b>> {
    let own = part(one);
    let node = design.root.walk().find(|node| node.path == own)?;
    let whole = node.hint("cad", "whole").and_then(Value::flag) == Some(true);
    let mut leaves = one.leaves.iter();
    let thread = leaves.find_map(|leaf| {
        let mut threads = known.iter();
        threads
            .find(|thread| thread.path == leaf.path)
            .map(|_| (leaf.pose.at, leaf.pose.x))
    })?;
    if !whole {
        return None;
    }
    let along = |leaf: &&Leaf| leaf.pose.x.cross(thread.1).size() < 1e-6;
    let heads: Vec<(Grip, Vec<Room>)> = one
        .leaves
        .iter()
        .filter(along)
        .filter_map(|leaf| head(leaf, one))
        .collect();
    let inside = heads
        .iter()
        .find(|(grip, _)| matches!(grip, Grip::Inside(_)));
    let found = inside.or_else(|| heads.first()).cloned();
    let cut = one.leaves.iter().filter(|leaf| leaf.cut).count();
    let plain = cut > 0 && one.leaves.len() - cut <= PIECES;
    if found.is_none() && !plain {
        return None;
    }
    let (grip, ends) = found.map_or((None, Vec::new()), |(grip, ends)| (Some(grip), ends));
    Some(Turned {
        body,
        own,
        grip,
        ends,
        axis: thread,
    })
}

fn declared(design: &Design, own: &str) -> Option<Own> {
    let mut path = own;
    loop {
        let node = design.root.walk().find(|node| node.path == path);
        if let Some(found) = node.and_then(|node: &Node| Own::read(node.fact("tool")?)) {
            return Some(found);
        }
        path = path.rsplit_once('.')?.0;
    }
}

fn held(bodies: &[Body], one: usize, small: &BTreeSet<usize>) -> Set {
    let mut keep = Set::from([one]);
    let mut open = vec![one];
    while let Some(now) = open.pop() {
        let Some(body) = bodies.get(now) else {
            continue;
        };
        for (index, other) in bodies.iter().enumerate() {
            if !keep.contains(&index) && touch(body, other, TOUCH) {
                keep.insert(index);
                if small.contains(&index) {
                    open.push(index);
                }
            }
        }
    }
    keep
}

fn small(design: &Design, bodies: &[Body]) -> BTreeSet<usize> {
    let flag = |body: &Body| {
        let own = part(body);
        let mut nodes = design.root.walk();
        nodes.any(|node| {
            node.path == own && node.hint("cad", "whole").and_then(Value::flag) == Some(true)
        })
    };
    let each = bodies.iter().enumerate().filter(|(_, body)| flag(body));
    each.map(|(index, _)| index).collect()
}

pub(crate) fn reach(
    design: &Design,
    bodies: &[Body],
    yard: &Yard<'_>,
) -> (Vec<Problem>, Vec<Unchecked>) {
    let known = threads(&design.root);
    let each = bodies.iter().enumerate();
    let found: Vec<Turned<'_>> = each
        .filter_map(|(index, body)| turned(design, index, body, &known))
        .collect();
    let (mut faults, mut open): (Vec<Problem>, Vec<Unchecked>) = (Vec::new(), Vec::new());
    if found.is_empty() || bodies.len() < 2 {
        return (faults, open);
    }
    let tools = Tools::shipped();
    let soft: Set = (0..bodies.len())
        .filter(|index| bodies.get(*index).is_some_and(|body| gives(design, body)))
        .collect();
    let mut pins: Option<BTreeSet<usize>> = None;
    for one in &found {
        let told = faults.iter().any(|known| known.at == one.own)
            || open.iter().any(|known| known.name == one.own);
        if told {
            continue;
        }
        let own = declared(design, one.own);
        let Some(grip) = one.grip.filter(|grip| own.is_some() || tools.know(*grip)) else {
            open.push(skip(
                Skip::Judged,
                one.own,
                "room for a tool: its head is no hexagon of a listed size; say its tool in the part that holds it, `tool = { d = 12 mm, length = 60 mm }`",
            ));
            continue;
        };
        let mates = found.iter().filter(|other| one.mates(other));
        let mates: Set = mates.map(|other| other.body).collect();
        let stop = |among: &dyn Fn(usize) -> bool| {
            let others = bodies.iter().enumerate();
            let others: Vec<(usize, &Body)> = others
                .filter(|(index, _)| {
                    !mates.contains(index) && !soft.contains(index) && among(*index)
                })
                .collect();
            tools.stopped(grip, own, &one.ends, &others)
        };
        if stop(&|_| true).is_none() {
            continue;
        }
        let pins = pins.get_or_insert_with(|| small(design, bodies));
        let Some(left) = yard.left(&held(bodies, one.body, pins)) else {
            open.push(skip(
                Skip::Judged,
                one.own,
                "room for a tool: something stands near, and there are too many parts to find what comes off first",
            ));
            continue;
        };
        let Some(stopped) = stop(&|index| left.contains(&index)) else {
            continue;
        };
        if own.is_none() && !tools.sure(grip) {
            open.push(skip(
                Skip::Judged,
                one.own,
                "room for a tool: no open spanner fits, and no socket of this size is listed; say its tool in the part that holds it, `tool = { d = 60 mm, length = 80 mm }`",
            ));
            continue;
        }
        let blocker = bodies.get(stopped.by).map_or("", |body| body.path.as_str());
        let path = bodies.get(one.body).map_or("", |body| body.path.as_str());
        let (file, line) = design.line(one.own).unwrap_or((design.file.as_str(), 1));
        faults.push(Problem {
            cause: Cause::Clash,
            file: file.to_owned(),
            line,
            at: one.own.to_owned(),
            message: format!(
                "no tool can turn {path}: {}; {blocker} is in the way, {} mm from its axis, and does not come off first",
                stopped.needs,
                size(stopped.gap)
            ),
            fix: format!(
                "move the screw away from {}, or cut a pocket there, or turn the screw round, or take one driven from inside its head; for a tool of your own write `tool = {{ d = 12 mm, length = 60 mm }}` in the part that holds the screw",
                blocker.split('#').next().unwrap_or(blocker)
            ),
        });
    }
    (faults, open)
}
