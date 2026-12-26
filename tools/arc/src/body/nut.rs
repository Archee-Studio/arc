use arc_cad::{Thread, regular_hex, threads};
use arc_design::{Design, Node, Value};
use arc_solid::{Body, Leaf, Pose, Shape, V3, touch};

use crate::Cause;
use crate::Problem;
use crate::ask::note::{base_path, node_map};
use crate::body::seat::size;
use crate::verify::{same_axis, turned_span};

const SAME: f64 = 0.05;
const NEAR: f64 = 0.5;
const TOUCH: f64 = 0.2;
const THINNEST: f64 = 0.5;

type Span = (f64, f64);

struct Rod<'b> {
    body: &'b Body,
    pose: Pose,
    r: f64,
    pitch: Option<f64>,
    spans: Vec<Span>,
}

struct Tapped<'b> {
    body: &'b Body,
    pose: Pose,
    r: f64,
    pitch: Option<f64>,
    span: Span,
    nut: bool,
}

struct Grip {
    held: f64,
    apart: f64,
}

fn length((from, to): Span) -> f64 {
    to - from
}

fn along(on: &Pose, from: &Pose, (a, b): Span) -> Span {
    let at = |x: f64| on.undo(from.apply(V3::X * x)).x;
    let (a, b) = (at(a), at(b));
    (a.min(b), a.max(b))
}

fn rods<'b>(bodies: &'b [Body], known: &[Thread]) -> Vec<Rod<'b>> {
    let mut out = Vec::new();
    for body in bodies {
        for leaf in body.leaves.iter().filter(|leaf| !leaf.cut && !leaf.fill) {
            let Some((low, high, inner, r)) = turned_span(leaf) else {
                continue;
            };
            if inner > SAME {
                continue;
            }
            let path = base_path(&leaf.path);
            let thread = known.iter().find(|one| !one.hole && one.path == path);
            out.push(Rod {
                body,
                pose: leaf.pose,
                r: thread.map_or(r, |one| one.major),
                pitch: thread.map(|one| one.pitch),
                spans: thread.map_or_else(|| vec![(low, high)], |one| one.spans.clone()),
            });
        }
    }
    out
}

fn hexagon(body: &Body) -> Option<&Leaf> {
    body.leaves.iter().find(|leaf| {
        let Shape::Extrude { outline, .. } = &leaf.shape else {
            return false;
        };
        !leaf.cut && regular_hex(outline).is_some()
    })
}

fn whole(node: Option<&&Node>) -> bool {
    node.and_then(|node| node.hint("cad", "whole"))
        .and_then(Value::flag)
        == Some(true)
}

fn shanked(body: &Body, hex: Option<&Leaf>) -> bool {
    let flat = hex.map_or(0.0, |hex| {
        let size = hex.shape.bounds().size();
        0.5 * size.y.min(size.z)
    });
    body.leaves.iter().any(|leaf| {
        !leaf.cut
            && turned_span(leaf).is_some_and(|(low, high, inner, r)| {
                inner < SAME && (high - low > 2.0 * r || r < flat - SAME)
            })
    })
}

fn tapped<'b>(design: &Design, bodies: &'b [Body], known: &[Thread]) -> Vec<Tapped<'b>> {
    let nodes = node_map(&design.root);
    let mut out = Vec::new();
    for body in bodies {
        let hex = hexagon(body);
        let hex = hex.filter(|_| !shanked(body, hex));
        let own = whole(nodes.get(base_path(&body.path)));
        for leaf in body.leaves.iter().filter(|leaf| leaf.cut && !leaf.fill) {
            let Some((low, high, _, r)) = turned_span(leaf) else {
                continue;
            };
            let path = base_path(&leaf.path);
            let thread = known.iter().find(|one| one.hole && one.path == path);
            let plain = hex.is_some_and(|hex| same_axis(&hex.pose, &leaf.pose).is_some());
            if thread.is_none() && !plain {
                continue;
            }
            out.push(Tapped {
                body,
                pose: leaf.pose,
                r: thread.map_or(r, |one| one.major),
                pitch: thread.map(|one| one.pitch),
                span: thread
                    .and_then(|one| one.spans.last().copied())
                    .unwrap_or((low, high)),
                nut: plain || own && !shanked(body, None),
            });
        }
    }
    out
}

fn fits(hole: &Tapped<'_>, rod: &Rod<'_>) -> bool {
    let pitch = hole
        .pitch
        .zip(rod.pitch)
        .is_none_or(|(one, two)| (one - two).abs() < SAME);
    pitch && (hole.r - rod.r).abs() < SAME
}

fn grip(hole: &Tapped<'_>, rod: &Rod<'_>) -> Grip {
    let spans = rod
        .spans
        .iter()
        .map(|span| along(&hole.pose, &rod.pose, *span));
    let mut out = Grip {
        held: 0.0,
        apart: f64::INFINITY,
    };
    for (from, to) in spans {
        let held = to.min(hole.span.1) - from.max(hole.span.0);
        out.held += held.max(0.0);
        out.apart = out.apart.min((-held).max(0.0));
    }
    out
}

fn problem(design: &Design, at: &str, message: String, fix: &str) -> Problem {
    let at = base_path(at);
    let (file, line) = design.line(at).unwrap_or((design.file.as_str(), 1));
    Problem {
        cause: Cause::Clash,
        file: file.to_owned(),
        line,
        at: at.to_owned(),
        message,
        fix: fix.to_owned(),
    }
}

fn nut(design: &Design, bodies: &[Body], hole: &Tapped<'_>, rods: &[Rod<'_>]) -> Option<Problem> {
    let mine = rods.iter().filter(|rod| {
        rod.body.path != hole.body.path && same_axis(&hole.pose, &rod.pose).is_some()
    });
    let mine: Vec<&Rod<'_>> = mine.collect();
    let name = &hole.body.path;
    let high = length(hole.span);
    let best = mine
        .iter()
        .filter(|rod| fits(hole, rod))
        .map(|rod| (*rod, grip(hole, rod)))
        .max_by(|a, b| {
            let held = a.1.held.total_cmp(&b.1.held);
            held.then_with(|| b.1.apart.total_cmp(&a.1.apart))
        });
    if let Some((rod, grip)) = best {
        let need = high - hole.pitch.or(rod.pitch).unwrap_or(0.0).max(SAME);
        if grip.held >= need {
            return None;
        }
        let bolt = &rod.body.path;
        let message = if grip.held > SAME {
            format!(
                "{name} is on only {} mm of the thread of {bolt}; the nut is {} mm high",
                size(grip.held),
                size(high)
            )
        } else {
            format!(
                "{name} is on no thread: the thread of {bolt} ends {} mm away from it",
                size(grip.apart)
            )
        };
        let fix = "make the bolt longer, its thread longer, or move the nut, so that the thread fills the nut";
        return Some(problem(design, name, message, fix));
    }
    let wrong = mine.iter().find(|rod| {
        let grip = grip(hole, rod);
        rod.pitch.is_some() && grip.held > SAME
    });
    if let Some(rod) = wrong {
        let message = format!(
            "{name} does not fit the thread of {}: {} mm across against {} mm, or another pitch",
            rod.body.path,
            size(2.0 * hole.r),
            size(2.0 * rod.r)
        );
        return Some(problem(
            design,
            name,
            message,
            "give the nut and the bolt one `size`",
        ));
    }
    let used = bodies
        .iter()
        .any(|other| other.path != *name && touch(hole.body, other, TOUCH));
    used.then(|| {
        problem(
            design,
            name,
            format!("{name} is on no thread: no bolt, screw or stud goes through it"),
            "add the bolt that belongs in it, or join the nut on its bolt",
        )
    })
}

fn hollow(rod: &Rod<'_>) -> bool {
    let middle = |(from, to): &Span| rod.pose.apply(V3::X * f64::midpoint(*from, *to));
    !rod.spans.iter().any(|span| rod.body.contains(middle(span)))
}

fn screw(design: &Design, rod: &Rod<'_>, holes: &[Tapped<'_>]) -> Option<Problem> {
    rod.pitch?;
    if hollow(rod) {
        return None;
    }
    let mine = holes.iter().filter(|hole| {
        hole.body.path != rod.body.path && same_axis(&hole.pose, &rod.pose).is_some()
    });
    let (mine, strange): (Vec<_>, Vec<_>) = mine
        .map(|hole| (hole, grip(hole, rod)))
        .partition(|(hole, _)| fits(hole, rod));
    let grips: Vec<(&Tapped<'_>, Grip)> = mine;
    if grips.iter().all(|(_, grip)| grip.held < SAME)
        && let Some((hole, _)) = strange
            .iter()
            .find(|(hole, grip)| !hole.nut && grip.held > rod.r)
    {
        let name = &rod.body.path;
        let message = format!(
            "{name} does not fit the thread of its hole in {}: {} mm across against {} mm, or another pitch",
            hole.body.path,
            size(2.0 * rod.r),
            size(2.0 * hole.r)
        );
        let fix = "give the screw and the hole one `size`";
        return Some(problem(design, name, message, fix));
    }
    let held: f64 = grips.iter().map(|(_, grip)| grip.held).sum();
    let near = grips
        .iter()
        .filter(|(hole, grip)| !hole.nut && grip.apart < NEAR)
        .min_by(|a, b| a.1.apart.total_cmp(&b.1.apart))?;
    let need = THINNEST * 2.0 * rod.r;
    (held < need - SAME).then(|| {
        let name = &rod.body.path;
        problem(
            design,
            name,
            format!(
                "{name} holds in {} by only {} mm of thread; even a thin nut has {} mm",
                near.0.body.path,
                size(held),
                size(need)
            ),
            "make the screw longer or the plate under its head thinner; one diameter of thread is usual in steel, one and a half in cast iron, two in aluminium",
        )
    })
}

pub(crate) fn nuts(design: &Design, bodies: &[Body]) -> Vec<Problem> {
    if bodies.len() < 2 {
        return Vec::new();
    }
    let known = threads(&design.root);
    let holes = tapped(design, bodies, &known);
    if holes.is_empty() {
        return Vec::new();
    }
    let rods = rods(bodies, &known);
    let mut out: Vec<Problem> = Vec::new();
    let nuts = holes.iter().filter(|hole| hole.nut);
    let nuts = nuts.filter_map(|hole| nut(design, bodies, hole, &rods));
    let screws = rods.iter().filter_map(|rod| screw(design, rod, &holes));
    for one in nuts.chain(screws) {
        if !out.iter().any(|known| known.at == one.at) {
            out.push(one);
        }
    }
    out
}
