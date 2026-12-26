use std::f64::consts::TAU;
use std::fmt::Write as _;

use arc_cad::{P2, Path2};

use crate::ring::{NEAR, Ring};
use crate::write::{Listed, Pen, list, number, wrapped};

#[derive(Clone, Copy, Debug)]
pub(crate) enum Seat {
    Face,
    Side { x: f64, way: P2 },
}

#[derive(Clone, Debug)]
pub(crate) struct Hole {
    pub(crate) ring: Ring,
    pub(crate) from: f64,
    pub(crate) to: f64,
    pub(crate) seat: Seat,
}

#[derive(Debug, Default)]
pub(crate) struct Cuts {
    pub(crate) text: String,
    pub(crate) solids: usize,
    pub(crate) library: bool,
}

#[derive(Clone, Debug)]
struct Drill {
    d: f64,
    depth: f64,
    host: String,
    at: P2,
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 2.0 * NEAR
}

fn circle(spots: &[P2]) -> Option<(f64, f64)> {
    let count = u32::try_from(spots.len()).ok()?;
    let r = spots.first()?.to(P2::default());
    if count < 3 || r < 1.0 || spots.iter().any(|p| !close(p.to(P2::default()), r)) {
        return None;
    }
    let step = TAU / f64::from(count);
    let turn = |p: &P2| (p.y.atan2(p.x) - TAU / 4.0).rem_euclid(step);
    let first = turn(spots.first()?);
    let same = |p: &P2| {
        let gap = (turn(p) - first).rem_euclid(step);
        gap.min(step - gap) * r < 2.0 * NEAR
    };
    let first = if step - first < 1e-6 { 0.0 } else { first };
    spots.iter().all(same).then(|| (r, first.to_degrees()))
}

fn grid(spots: &[P2]) -> Option<(Vec<f64>, Vec<f64>)> {
    let pick = |get: &dyn Fn(&P2) -> f64| {
        let mut all: Vec<f64> = spots.iter().map(get).collect();
        all.sort_by(f64::total_cmp);
        all.dedup_by(|a, b| close(*a, *b));
        all
    };
    let (xs, ys) = (pick(&|p| p.x), pick(&|p| p.y));
    (xs.len() * ys.len() == spots.len()).then_some((xs, ys))
}

fn row(pen: &Pen, name: &str, values: &[f64]) -> Option<String> {
    match values {
        [] => None,
        [one] if one.abs() < 1e-4 => None,
        [one] => Some(format!("{name} = {}", pen.size(*one))),
        many => {
            let many: Vec<String> = many.iter().map(|one| pen.size(*one)).collect();
            Some(format!("{name} = [{}]", many.join(", ")))
        }
    }
}

fn record(fields: &[Option<String>]) -> String {
    let fields: Vec<&str> = fields.iter().flatten().map(String::as_str).collect();
    if fields.is_empty() {
        String::new()
    } else {
        format!(" {{ {} }}", fields.join(", "))
    }
}

pub(crate) fn pattern(pen: &Pen, spots: &[P2]) -> Option<String> {
    if let [one] = spots {
        return Some(record(&[
            row(pen, "at", &[one.x]),
            row(pen, "across", &[one.y]),
        ]));
    }
    if let Some((r, turn)) = circle(spots) {
        let turn = (turn > 1e-4).then(|| format!("around = {} deg", number(turn)));
        return Some(record(&[
            Some(format!("across = {}", pen.about(r))),
            turn,
            Some(format!("count = {}", spots.len())),
        ]));
    }
    let (xs, ys) = grid(spots)?;
    Some(record(&[row(pen, "at", &xs), row(pen, "across", &ys)]))
}

fn sided(
    hole: &Hole,
    (x, way): (f64, P2),
    own: &Ring,
    listed: Option<&Listed>,
) -> Option<(String, P2)> {
    let middle = hole.ring.extent()?.middle();
    let along = way.left();
    let spot = along.dot(middle);
    for (index, path) in own.paths.iter().enumerate() {
        let Path2::Line(a, b) = path else { continue };
        let run = a.way(*b);
        let out = P2::new(run.y, -run.x);
        let facing = out.dot(way);
        if facing.abs() < 1.0 - 1e-6 {
            continue;
        }
        let level = way.dot(*a);
        let wanted = if facing > 0.0 { hole.to } else { hole.from };
        let (from, to) = (along.dot(*a), along.dot(*b));
        let held = spot > from.min(to) - NEAR && spot < from.max(to) + NEAR;
        if (level - wanted).abs() > 5.0 * NEAR || !held {
            continue;
        }
        if let Some((side, start)) = listed.and_then(|listed| listed.sides.get(&index)) {
            let across = (spot - along.dot(*start)).abs();
            return Some((format!("side{side}"), P2::new(x, across)));
        }
        if listed.is_none() {
            let (name, across) = match (out.x.abs() > 0.5, out.x + out.y > 0.0) {
                (true, true) => ("back", -middle.y),
                (true, false) => ("front", middle.y),
                (false, true) => ("top", middle.x),
                (false, false) => ("bottom", -middle.x),
            };
            return Some((name.to_owned(), P2::new(x, across)));
        }
    }
    None
}

pub(crate) fn holes(
    found: &[Hole],
    pen: &Pen,
    (length, word): (f64, &str),
    own: &Ring,
    listed: Option<&Listed>,
) -> Cuts {
    let mut out = Cuts::default();
    let mut drills: Vec<Drill> = Vec::new();
    let mut rest: Vec<(&Hole, f64)> = Vec::new();
    for hole in found {
        let depth = hole.to - hole.from;
        let Some((at, r)) = hole.ring.disc() else {
            rest.push((hole, depth));
            continue;
        };
        let (host, at) = match hole.seat {
            Seat::Side { x, way } => match sided(hole, (x, way), own, listed) {
                Some(found) => found,
                None => continue,
            },
            Seat::Face if close(hole.to, length) => ("end".to_owned(), at),
            Seat::Face if close(hole.from, 0.0) => ("start".to_owned(), P2::new(at.x, -at.y)),
            Seat::Face => {
                rest.push((hole, depth));
                continue;
            }
        };
        drills.push(Drill {
            d: 2.0 * r,
            depth,
            host,
            at,
        });
    }
    let mut groups: Vec<Vec<Drill>> = Vec::new();
    for drill in drills {
        let same = groups.iter_mut().find(|group| {
            group.first().is_some_and(|one| {
                close(one.d, drill.d) && close(one.depth, drill.depth) && one.host == drill.host
            })
        });
        match same {
            Some(group) => group.push(drill),
            None => groups.push(vec![drill]),
        }
    }
    let deep = |depth: f64| {
        if close(depth, length) {
            word.to_owned()
        } else {
            pen.size(depth)
        }
    };
    let mut lines: Vec<String> = Vec::new();
    let single = groups.len() == 1;
    for (index, group) in groups.iter().enumerate() {
        let Some(one) = group.first() else { continue };
        let name = match (single, group.len()) {
            (true, 1) => "bore".to_owned(),
            (true, _) => "holes".to_owned(),
            (false, 1) => format!("bore{}", index + 1),
            (false, _) => format!("holes{}", index + 1),
        };
        let spots: Vec<P2> = group.iter().map(|drill| drill.at).collect();
        let made = format!(
            "hole {{ d = {}, depth = {} }}",
            pen.across(one.d),
            deep(one.depth)
        );
        if let Some(place) = pattern(pen, &spots) {
            lines.push(format!("{name} = {made}"));
            lines.push(format!("join {name} in body.{}{place}", one.host));
            out.solids += 1;
            continue;
        }
        let size = format!("{name}_d");
        lines.push(format!("{size} = {}", pen.across(one.d)));
        for (count, spot) in spots.iter().enumerate() {
            let name = format!("{name}_{}", count + 1);
            let place = pattern(pen, &[*spot]).unwrap_or_default();
            lines.push(format!(
                "{name} = hole {{ d = {size}, depth = {} }}",
                deep(one.depth)
            ));
            lines.push(format!("join {name} in body.{}{place}", one.host));
            out.solids += 1;
        }
    }
    let many = rest.len() > 1;
    for (index, (hole, depth)) in rest.into_iter().enumerate() {
        let name = if many {
            format!("window{}", index + 1)
        } else {
            "window".to_owned()
        };
        let listed = list(&hole.ring, pen);
        let at = if close(hole.from, 0.0) {
            String::new()
        } else {
            format!(" {{ at = {} }}", pen.size(hole.from))
        };
        lines.push(format!(
            "{name} = extrude {{ cut = true, length = {}, outline = {} }}",
            deep(depth),
            wrapped(&listed.items)
        ));
        lines.push(format!("join {name} on body{at}"));
        out.solids += 1;
    }
    for line in &lines {
        if writeln!(out.text, "  {line}").is_err() {
            break;
        }
    }
    out.library = lines.iter().any(|line| line.contains(" = hole {"));
    out
}
