use std::f64::consts::TAU;

use arc_kernel::solid::{FeatureKind, Outline, Point, Vertex};

use super::Path;
use super::bevel;
use super::build::Ease;
use crate::lower::value::{Value, Wrong};

const NEAR: f64 = 1e-9;
const SLACK_REL: f64 = 1e-4;
const SHARP: Ease = Ease::Round(0.0);

mod geom;
mod piece;

use geom::{curve, joint, push};
pub(super) use piece::side_index;
pub(crate) use piece::{Trace, trace, traces};

#[derive(Clone, Copy, Debug)]
enum Mark {
    Disc { at: Point, r: f64 },
    Line { at: Point, way: Point },
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Link {
    Straight,
    Fillet(f64),
    Round(f64),
}

#[derive(Clone, Copy, Debug)]
struct Step {
    mark: Mark,
    corner: Ease,
    link: Link,
    ends: Option<(Point, Point)>,
}

#[derive(Clone, Copy, Debug)]
struct Joint {
    out: Point,
    back: Point,
    middle: Point,
    sweep: f64,
}

fn less(a: Point, b: Point) -> Point {
    (a.0 - b.0, a.1 - b.1)
}

fn far(at: Point, way: Point, size: f64) -> Point {
    (way.0.mul_add(size, at.0), way.1.mul_add(size, at.1))
}

fn dot(a: Point, b: Point) -> f64 {
    a.0.mul_add(b.0, a.1 * b.1)
}

const fn left(way: Point) -> Point {
    (-way.1, way.0)
}

fn unit(way: Point) -> Option<Point> {
    let size = way.0.hypot(way.1);
    (size > NEAR).then_some((way.0 / size, way.1 / size))
}

fn length(value: &Value) -> Option<f64> {
    value
        .number()
        .filter(|q| q.dims == [6, 0, 0, 0, 0] || (q.base.abs() < 1e-12 && q.dims == [0; 5]))
        .map(|quantity| quantity.base)
}

fn read(item: &Value) -> Result<Step, Wrong> {
    let wrong = |message: String| {
        Wrong::new(
            message,
            "write [10 mm, 20 mm], { at = [0 mm, 0 mm], r = 24 mm } or { from = [0 mm, 0 mm], to = [0 mm, 50 mm] }",
        )
    };
    if let Value::List(items) = item {
        let sizes: Option<Vec<f64>> = items.iter().map(length).collect();
        let (at, corner) = match sizes.as_deref() {
            Some([x, y]) => ((*x, *y), 0.0),
            Some([x, y, corner]) => ((*x, *y), *corner),
            _ => return Err(wrong("a corner must be two or three lengths".to_owned())),
        };
        return Ok(Step {
            mark: Mark::Disc { at, r: 0.0 },
            corner: Ease::Round(corner),
            link: Link::Straight,
            ends: Some((at, at)),
        });
    }
    let Value::Record(fields) = item else {
        return Err(wrong(format!("an outline cannot hold {}", item.what())));
    };
    let known = [
        "at", "r", "hollow", "from", "to", "fillet", "round", "chamfer", "name", "curve",
    ];
    if let Some((name, _)) = fields
        .iter()
        .find(|(name, _)| !known.contains(&name.as_str()))
    {
        return Err(wrong(format!("an outline has no `{name}`")));
    }
    let place = |name: &str| match item.field(name) {
        Some(Value::List(pair)) => match pair.as_slice() {
            [x, y] => Some((length(x)?, length(y)?)),
            _ => None,
        },
        _ => None,
    };
    let size = |name: &str| item.field(name).and_then(length);
    let mark = match (place("at"), place("from"), place("to")) {
        (Some(at), None, None) => {
            let r = size("r").unwrap_or(0.0);
            if r < 0.0 {
                return Err(wrong("a disc radius cannot be negative".to_owned()));
            }
            let hollow = item.field("hollow").and_then(Value::flag) == Some(true);
            Mark::Disc {
                at,
                r: if hollow { -r } else { r },
            }
        }
        (None, Some(from), Some(to)) => Mark::Line {
            at: from,
            way: unit(less(to, from))
                .ok_or_else(|| wrong("`from` and `to` are the same place".to_owned()))?,
        },
        _ => return Err(wrong("this is neither a disc nor a line".to_owned())),
    };
    let link = match (size("fillet"), size("round")) {
        (None, None) => Link::Straight,
        (Some(size), None) => Link::Fillet(size),
        (None, Some(size)) => Link::Round(size),
        _ => {
            return Err(wrong(
                "`fillet` and `round` ask for two curves here".to_owned(),
            ));
        }
    };
    let spot = matches!(mark, Mark::Disc { r, .. } if r.abs() < NEAR);
    let corner = match item.field("chamfer") {
        None => Ease::Round(0.0),
        Some(value) if spot && link == Link::Straight => Ease::Cut(bevel::read("chamfer", value)?),
        Some(_) => {
            return Err(Wrong::new(
                "a chamfer needs a sharp corner between two straight lines",
                "write { at = [10 mm, 20 mm], chamfer = 2 mm }",
            ));
        }
    };
    Ok(Step {
        mark,
        corner,
        link,
        ends: place("from")
            .zip(place("to"))
            .or_else(|| place("at").filter(|_| spot).map(|at| (at, at))),
    })
}

fn name(step: &Step, index: usize) -> String {
    match step.mark {
        Mark::Disc { r, .. } if r.abs() < NEAR => format!("corner {}", index + 1),
        Mark::Disc { .. } => format!("disc {}", index + 1),
        Mark::Line { .. } => format!("line {}", index + 1),
    }
}

fn tips(steps: &mut [Step]) -> Result<Joint, Wrong> {
    for end in [steps.len().saturating_sub(1), 0] {
        if let Some(step) = steps.get_mut(end) {
            (step.corner, step.link) = (SHARP, if end == 0 { step.link } else { Link::Straight });
        }
    }
    let first = steps.first().and_then(|step| step.ends);
    let last = steps.last().and_then(|step| step.ends);
    let Some(((back, _), (_, out))) = first.zip(last) else {
        return Err(Wrong::new(
            "an open line must start and end at a corner or a line",
            "put the place on the disc where the curve starts or ends next to it, such as [24 mm, 0 mm]",
        ));
    };
    Ok(Joint {
        out,
        back,
        middle: out,
        sweep: 0.0,
    })
}

fn joints(steps: &[Step], tips: Option<Joint>) -> Result<Vec<Joint>, Wrong> {
    let count = steps.len();
    let mut joints = Vec::new();
    for (index, (a, b)) in steps.iter().zip(steps.iter().cycle().skip(1)).enumerate() {
        if let Some(tips) = tips.filter(|_| index + 1 == count) {
            joints.push(tips);
            continue;
        }
        let found = joint(a, b).ok_or_else(|| {
            let (one, two) = (name(a, index), name(b, (index + 1) % count));
            match (a.link, a.mark, b.mark) {
                (Link::Straight, Mark::Line { .. }, _) | (Link::Straight, _, Mark::Line { .. }) => {
                    Wrong::new(
                        format!("{one} and {two} meet, but not how"),
                        "add `fillet = 5 mm` for an inner corner or `round = 5 mm` for an outer one; 0 mm keeps it sharp",
                    )
                }
                (Link::Straight, ..) => Wrong::new(
                    format!("no line touches {one} and then {two}: they cross or one is inside the other"),
                    "add `fillet` or `round` to the first, or check their places and radii",
                ),
                (_, Mark::Line { way: first, .. }, Mark::Line { way: next, .. })
                    if dot(left(first), next).abs() < NEAR =>
                {
                    Wrong::new(
                        format!("{one} and {two} are parallel, so a radius does not say where they join"),
                        "put a disc between them: { at = [45 mm, 0 mm], r = 10 mm }; at the bottom of a slot add hollow = true",
                    )
                }
                _ => Wrong::new(
                    format!("no curve of this radius touches {one} and then {two}"),
                    "use a larger radius, or check their places",
                ),
            }
        })?;
        joints.push(found);
    }
    Ok(joints)
}

pub(super) fn straight(items: &[Value], index: usize) -> Option<(Point, Point)> {
    let steps = items.iter().map(read).collect::<Result<Vec<_>, _>>().ok()?;
    let joints = joints(&steps, None).ok()?;
    let (step, after) = (steps.get(index)?, joints.get(index)?);
    let (from, to) = match (step.mark, step.link) {
        (Mark::Line { .. }, _) => {
            let before = index
                .checked_sub(1)
                .map_or(joints.last(), |i| joints.get(i))?;
            (before.back, after.out)
        }
        (Mark::Disc { .. }, Link::Straight) => (after.out, after.back),
        _ => return None,
    };
    let gap = less(to, from);
    (gap.0.hypot(gap.1) > 1e-6).then_some((from, to))
}

pub(super) fn trail(items: &[Value], path: Path) -> Result<Vec<(Vertex, Ease)>, Wrong> {
    let open = path == Path::Open;
    let mut steps = items.iter().map(read).collect::<Result<Vec<_>, _>>()?;
    let tips = if open { Some(tips(&mut steps)?) } else { None };
    let count = steps.len();
    if let [
        Step {
            mark: Mark::Disc { at, r },
            ..
        },
    ] = steps.as_slice()
        && *r > NEAR
    {
        let side = |x: f64| Vertex {
            x: at.0 + x,
            y: at.1,
            bulge: 1.0,
        };
        return Ok(vec![(side(*r), SHARP), (side(-r), SHARP)]);
    }
    if count < 2 && !matches!(steps.as_slice(), [Step { mark: Mark::Line { .. }, .. }] if open) {
        return Err(Wrong::new(
            "this outline goes nowhere",
            "give one disc, two discs, or three corners",
        ));
    }
    let joints = joints(&steps, tips)?;
    let mut out = Vec::new();
    if let Some(tips) = tips {
        push(&mut out, tips.back, 0.0, SHARP);
    }
    let before = joints.iter().cycle().skip(count.saturating_sub(1));
    for ((step, before), after) in steps.iter().zip(before).zip(&joints) {
        match step.mark {
            Mark::Disc { at, r } if r.abs() > NEAR => {
                let angle = |p: Point| {
                    let (x, y) = less(p, at);
                    y.atan2(x)
                };
                let sign = r.signum();
                let sweep = ((angle(after.out) - angle(before.back)) * sign).rem_euclid(TAU);
                if sweep > 1e-7 && TAU - sweep > 1e-7 {
                    curve(&mut out, at, before.back, sweep * sign);
                }
            }
            Mark::Line { way, .. } if dot(less(after.out, before.back), way) < -0.02 => {
                return Err(Wrong::new(
                    "a line of this outline is too short for the curves at its ends",
                    "use smaller radii, or check the order of the list",
                ));
            }
            _ => {}
        }
        let sharp = less(after.back, after.out);
        match step.mark {
            Mark::Disc { at, r } if step.link == Link::Straight && r.abs() < NEAR => {
                push(&mut out, at, 0.0, step.corner);
            }
            _ if step.link == Link::Straight => push(&mut out, after.out, 0.0, SHARP),
            _ if sharp.0.hypot(sharp.1) < 1e-6 => push(&mut out, after.out, 0.0, SHARP),
            _ => {
                curve(&mut out, after.middle, after.out, after.sweep);
                push(&mut out, after.back, 0.0, SHARP);
            }
        }
    }
    Ok(out)
}

fn flip(outline: &mut Outline) {
    if outline.vertices.len() < 2 {
        return;
    }
    let mut bulges: Vec<f64> = outline
        .vertices
        .iter()
        .rev()
        .map(|vertex| {
            if vertex.bulge.abs() > 0.0 {
                -vertex.bulge
            } else {
                0.0
            }
        })
        .collect();
    bulges.rotate_left(1);
    outline.vertices.reverse();
    for (vertex, bulge) in outline.vertices.iter_mut().zip(bulges) {
        vertex.bulge = bulge;
    }
}

fn flip_kinds(kinds: &mut [FeatureKind]) {
    if kinds.len() < 2 {
        return;
    }
    kinds.reverse();
    kinds.rotate_left(1);
}

pub(super) fn normalize_tagged(outline: &mut Outline, kinds: &mut [FeatureKind]) {
    let chords = outline.chords(0.05);
    let area: f64 = chords.iter().map(|(a, b)| dot(left(*a), *b)).sum();
    if area < 0.0 {
        flip(outline);
        flip_kinds(kinds);
    }
}

pub(super) fn sound_tagged(
    outline: &mut Outline,
    kinds: &mut [FeatureKind],
) -> Result<(), Wrong> {
    let chords = outline.chords(0.05);
    if let Some((x, y)) = crossing(&chords) {
        return Err(Wrong::new(
            format!("this outline crosses itself near [{x:.2} mm, {y:.2} mm]"),
            "list its items in order around the shape, counter-clockwise; give a disc that bites into the shape `hollow = true`",
        ));
    }
    let area: f64 = chords.iter().map(|(a, b)| dot(left(*a), *b)).sum();
    if area < 0.0 {
        flip(outline);
        flip_kinds(kinds);
    }
    Ok(())
}

fn crossing(chords: &[(Point, Point)]) -> Option<Point> {
    for (index, (a, b)) in chords.iter().enumerate() {
        for (c, d) in chords.iter().skip(index + 2) {
            let (one, two) = (less(*b, *a), less(*d, *c));
            let cross = dot(left(one), two);
            if cross.abs() < 1e-12 {
                continue;
            }
            let gap = less(*c, *a);
            let s = dot(left(gap), two) / cross;
            let t = dot(left(gap), one) / cross;
            let open = 1e-6..1.0 - 1e-6;
            if open.contains(&s) && open.contains(&t) {
                return Some(far(*a, one, s));
            }
        }
    }
    None
}
