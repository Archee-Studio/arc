use std::path::Path;

use acadrust::entities::EntityType;
use acadrust::{CadDocument, Handle, Vector3};
use arc_drawing::{Part, Twin, twins};
use arc_syntax::Lines as _;

use crate::change::facts::{ends, kind};
use crate::change::short;

const NEAR: f64 = 1e-3;

struct Moved {
    handle: Handle,
    space: Handle,
    was: (Vector3, f64),
    now: (Vector3, f64),
}

struct Left {
    handle: Handle,
    at: String,
    by: [f64; 2],
}

const fn round(entity: &EntityType) -> Option<(Vector3, f64)> {
    match entity {
        EntityType::Circle(own) => Some((own.center, own.radius)),
        EntityType::Arc(own) => Some((own.center, own.radius)),
        _ => None,
    }
}

fn moved(old: &CadDocument, new: &CadDocument) -> Vec<Moved> {
    let pairs = old.entities().filter_map(|entity| {
        let (handle, space) = (entity.common().handle, entity.common().owner_handle);
        let was = round(entity)?;
        let now = round(new.get_entity(handle)?)?;
        let same = was.0.distance(&now.0) < NEAR && (was.1 - now.1).abs() < NEAR;
        (!same).then_some(Moved {
            handle,
            space,
            was,
            now,
        })
    });
    pairs.collect()
}

fn close(a: Vector3, b: [f64; 2]) -> bool {
    (a.x - b[0]).hypot(a.y - b[1]) < 0.01
}

fn stayed<'d>(
    old: &'d CadDocument,
    new: &'d CadDocument,
    space: Handle,
) -> impl Iterator<Item = (&'d EntityType, Vector3, Vector3)> {
    old.entities().filter_map(move |entity| match entity {
        EntityType::Line(own) => {
            let kept = new.get_entity(own.common.handle) == Some(entity);
            let beside = own.common.owner_handle == space;
            (kept && beside).then_some((entity, own.start, own.end))
        }
        _ => None,
    })
}

fn beside(own: &Moved, twin: &Twin, old: &CadDocument, new: &CadDocument) -> Vec<Left> {
    let side = match twin.part {
        Part::Low => -1.0,
        Part::Middle => 0.0,
        Part::High => 1.0,
    };
    let along = |at: Vector3| if twin.upright { at.x } else { at.y };
    let level = |(at, r): (Vector3, f64)| along(at) + side * r;
    let by = level(own.now) - level(own.was);
    if by.abs() < NEAR {
        return Vec::new();
    }
    let [from, to] = twin.ends;
    let word = if twin.upright { "x" } else { "y" };
    let lines = stayed(old, new, own.space).filter(|(_, a, b)| {
        (close(*a, from) && close(*b, to)) || (close(*a, to) && close(*b, from))
    });
    lines
        .map(|(entity, a, _)| Left {
            handle: entity.common().handle,
            at: format!("{word} = {}", short(along(a))),
            by: if twin.upright { [by, 0.0] } else { [0.0, by] },
        })
        .collect()
}

fn crosses(own: &Moved, old: &CadDocument, new: &CadDocument) -> Vec<Left> {
    let (from, to) = (own.was.0, own.now.0);
    if from.distance(&to) < NEAR {
        return Vec::new();
    }
    let marks = stayed(old, new, own.space).filter(|(_, a, b)| {
        let middle = Vector3::new(f64::midpoint(a.x, b.x), f64::midpoint(a.y, b.y), a.z);
        middle.distance(&from) < 0.01 && a.distance(b) < 8.0 * own.was.1
    });
    marks
        .map(|(entity, ..)| Left {
            handle: entity.common().handle,
            at: "through its old centre".to_owned(),
            by: [to.x - from.x, to.y - from.y],
        })
        .collect()
}

fn sizes(lines: &[Left], old: &CadDocument, new: &CadDocument) -> Vec<String> {
    let on = |at: Vector3| {
        lines.iter().any(|line| {
            let Some(EntityType::Line(own)) = old.get_entity(line.handle) else {
                return false;
            };
            let whole = own.start.distance(&own.end);
            (own.start.distance(&at) + own.end.distance(&at) - whole).abs() < NEAR
        })
    };
    let held = new.entities().filter_map(|entity| {
        let EntityType::Dimension(size) = entity else {
            return None;
        };
        let kept = old.get_entity(entity.common().handle) == Some(entity);
        let (a, b) = ends(size)?;
        (kept && (on(a) || on(b))).then(|| format!("{:X}", entity.common().handle.value()))
    });
    held.collect()
}

fn told(own: &Moved, lines: &[Left], old: &CadDocument, new: &CadDocument) -> String {
    let names: Vec<String> = lines
        .iter()
        .map(|line| format!("line {:X} ({})", line.handle.value(), line.at))
        .collect();
    let name = own.handle.value();
    let mut out = format!(
        "note: {} {name:X} changed, but the same feature did not follow at {}; add to the change file:",
        old.get_entity(own.handle).map_or("shape", kind),
        names.join(", ")
    );
    let mut ways: Vec<([f64; 2], Vec<String>)> = Vec::new();
    for line in lines {
        let test = format!("l.handle == \"{:X}\"", line.handle.value());
        let same = |by: &[f64; 2]| (by[0] - line.by[0]).hypot(by[1] - line.by[1]) < NEAR;
        match ways.iter_mut().find(|(by, _)| same(by)) {
            Some((_, tests)) if tests.contains(&test) => {}
            Some((_, tests)) => tests.push(test),
            None => ways.push((line.by, vec![test])),
        }
    }
    for (index, ([x, y], tests)) in ways.iter().enumerate() {
        out.line(format_args!(""));
        out.line(format_args!("change follow_{name:x}_{} {{", index + 1));
        out.line(format_args!("  for l in line"));
        out.line(format_args!("  where {}", tests.join(" or ")));
        out.line(format_args!(
            "  move l {{ by = [{} mm, {} mm] }}",
            short(*x),
            short(*y)
        ));
        out.add(format_args!("}}"));
    }
    let sizes = sizes(lines, old, new);
    if !sizes.is_empty() {
        out.line(format_args!(""));
        out.add(format_args!(
            "note: size {} ends on these lines; set its value too",
            sizes.join(", ")
        ));
    }
    out
}

pub(in crate::change) fn left(file: &str, old: &CadDocument, new: &CadDocument) -> Vec<String> {
    let moved = moved(old, new);
    if moved.is_empty() {
        return Vec::new();
    }
    let rounds: Vec<([f64; 2], f64)> = moved
        .iter()
        .map(|own| ([own.was.0.x, own.was.0.y], own.was.1))
        .collect();
    let Ok(found) = twins(Path::new(file), &rounds) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (index, own) in moved.iter().enumerate() {
        let mut lines = crosses(own, old, new);
        for twin in found.iter().filter(|twin| twin.round == index) {
            lines.extend(beside(own, twin, old, new));
        }
        if !lines.is_empty() {
            out.push(told(own, &lines, old, new));
        }
    }
    out
}
