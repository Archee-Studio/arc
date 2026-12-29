use arc_kernel::solid::Point;

use super::{Link, Mark, NEAR, Step, far, joints, less, name, read, unit};
use crate::lower::kind::build::Ease;
use crate::lower::kind::edge;
use crate::lower::value::Value;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Trace {
    Spot(Point),
    Line(Point, Point),
    Disc { at: Point, r: f64 },
}

fn names(items: &[Value], steps: &[Step]) -> Vec<String> {
    let given = |item: &Value| item.field("name").and_then(Value::text).map(str::to_owned);
    steps
        .iter()
        .enumerate()
        .map(|(index, step)| {
            let usual = || name(step, index).replace(' ', "");
            items.get(index).and_then(given).unwrap_or_else(usual)
        })
        .collect()
}

fn bend(steps: &[Step], index: usize) -> Option<Trace> {
    let step = steps.get(index)?;
    if let Ease::Round(radius) = step.corner
        && radius > NEAR
    {
        let count = steps.len();
        let at = |index: usize| steps.get(index % count)?.ends.map(|ends| ends.0);
        let (corner, before, after) = (at(index)?, at(index + count - 1)?, at(index + 1)?);
        let (u, v) = (unit(less(before, corner))?, unit(less(after, corner))?);
        let half = (u.0 - v.0).hypot(u.1 - v.1) / 2.0;
        let way = unit((u.0 + v.0, u.1 + v.1))?;
        return Some(Trace::Disc {
            at: far(corner, way, radius / half),
            r: radius,
        });
    }
    let r = match step.link {
        Link::Fillet(r) | Link::Round(r) if r > NEAR => r,
        _ => return None,
    };
    let joints = joints(steps, None).ok()?;
    let at = joints.get(index)?.middle;
    Some(Trace::Disc { at, r })
}

pub(in crate::lower::kind) fn side_index(items: &[Value], wanted: &str) -> Option<usize> {
    let steps = items.iter().map(read).collect::<Result<Vec<_>, _>>().ok()?;
    let (piece, after) = wanted.split_once('.').unwrap_or((wanted, ""));
    if !matches!(after, "" | "side") {
        return None;
    }
    let (word, copy) = piece.split_once('#').unwrap_or((piece, "1"));
    let copy = copy.parse::<usize>().ok()?.checked_sub(1)?;
    let names = names(items, &steps);
    let mut same = names.iter().enumerate().filter(|(_, name)| *name == word);
    same.nth(copy).map(|(index, _)| index)
}

#[must_use]
pub(crate) fn trace(items: &[Value], wanted: &str) -> Option<Trace> {
    let steps = items.iter().map(read).collect::<Result<Vec<_>, _>>().ok()?;
    if crate::lower::kind::side(wanted).is_some()
        && let Some((a, b)) = edge(items, wanted)
    {
        return Some(Trace::Line(a, b));
    }
    let (piece, after) = wanted.split_once('.').unwrap_or((wanted, ""));
    let (word, copy) = piece.split_once('#').unwrap_or((piece, "1"));
    let copy = copy.parse::<usize>().ok()?.checked_sub(1)?;
    let names = names(items, &steps);
    let curve = |item: &Value| item.field("curve").and_then(Value::text) == Some(word);
    if let Some(index) = items.iter().position(curve) {
        return bend(&steps, index);
    }
    let mut same = names.iter().enumerate().filter(|(_, name)| *name == word);
    let (index, _) = same.nth(copy)?;
    let side = || edge(items, &format!("side{}", index + 1)).map(|(a, b)| Trace::Line(a, b));
    match (after, steps.get(index)?.mark) {
        ("", Mark::Disc { at, r }) if r.abs() < NEAR => Some(Trace::Spot(at)),
        ("", Mark::Disc { at, r }) => Some(Trace::Disc { at, r: r.abs() }),
        ("", Mark::Line { .. }) | ("side", _) => side(),
        ("fillet" | "round", _) => bend(&steps, index),
        _ => None,
    }
}

#[must_use]
pub(crate) fn traces(items: &[Value]) -> Vec<String> {
    let steps = items.iter().map(read).collect::<Result<Vec<_>, _>>();
    steps.map_or_else(|_| Vec::new(), |steps| names(items, &steps))
}
