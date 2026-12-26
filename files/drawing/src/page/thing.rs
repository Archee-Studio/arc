use std::f64::consts::TAU;

use arc_cad::{Ink, P2, Path2};

use super::{Seen, stated};
use crate::ink::{Kind, Mark};
use crate::ring::{Hand, extent, far, moved};

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Body {
    Path(Path2),
    Outline(Vec<Path2>),
    Size {
        kind: Kind,
        value: f64,
        stated: Option<f64>,
        spots: Vec<P2>,
    },
    Note {
        at: P2,
        pointed: bool,
    },
}

#[derive(Clone, Debug)]
pub(crate) struct Thing {
    pub(crate) name: String,
    pub(crate) ink: Ink,
    pub(crate) body: Body,
    pub(crate) text: String,
    pub(crate) on: Vec<String>,
}

pub(crate) fn short(value: f64) -> String {
    let text = format!("{value:.2}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0" } else { text }.to_owned()
}

impl Thing {
    pub(crate) fn far(&self, p: P2) -> f64 {
        let near = |spots: &mut dyn Iterator<Item = f64>| spots.fold(f64::INFINITY, f64::min);
        match &self.body {
            Body::Path(path) => far(path, p),
            Body::Outline(paths) => near(&mut paths.iter().map(|path| far(path, p))),
            Body::Size { spots, .. } => near(&mut spots.iter().map(|spot| spot.to(p))),
            Body::Note { at, .. } => at.to(p),
        }
    }

    pub(crate) const fn solid(&self) -> bool {
        matches!(self.body, Body::Path(_))
    }
}

fn kind(ink: Ink, path: &Path2) -> &'static str {
    match ink {
        Ink::Hidden => "hidden",
        Ink::Center => "centre",
        Ink::Thin => "thin",
        _ => match path {
            Path2::Line(..) => "line",
            Path2::Arc { sweep, .. } if sweep.abs() > TAU - 1e-6 => "circle",
            Path2::Arc { .. } => "arc",
            _ => "curve",
        },
    }
}

fn named(things: &[Thing], word: &str) -> String {
    let count = things
        .iter()
        .filter(|thing| {
            thing
                .name
                .strip_prefix(word)
                .is_some_and(|rest| rest.chars().all(|c| c.is_ascii_digit()))
        })
        .count();
    format!("{word}{}", count + 1)
}

fn threaded(rows: Vec<(Ink, Path2, P2)>, tiny: f64) -> Vec<(Ink, Path2, P2)> {
    let crumb = |path: &Path2| {
        path.length() < tiny && matches!(path, Path2::Arc { sweep, .. } if sweep.abs() < 0.5)
    };
    let (mut left, mut out): (Vec<_>, Vec<_>) = rows.into_iter().partition(|row| crumb(&row.1));
    while let Some((ink, first, _)) = left.pop() {
        let mut points = vec![first.at(0.0), first.at(0.5), first.at(1.0)];
        let mut held = vec![first];
        for _ in 0..2 {
            while let Some(end) = points.last().copied() {
                let way = points.iter().rev().nth(1).map_or(end, |p| p.way(end));
                let next = left.iter().enumerate().find_map(|(index, (own, path, _))| {
                    let back = [false, true].into_iter().find(|back| {
                        let (a, b) = if *back { (1.0, 0.5) } else { (0.0, 0.5) };
                        let (a, b) = (path.at(a), path.at(b));
                        a.to(end) < 0.02 && a.way(b).dot(way) > 0.8
                    });
                    (*own == ink).then_some(())?;
                    back.map(|back| (index, back))
                });
                let Some((index, back)) = next else { break };
                let (_, path, _) = left.swap_remove(index);
                let end = if back { 0.0 } else { 1.0 };
                points.extend([path.at(0.5), path.at(end)]);
                held.push(path);
            }
            points.reverse();
        }
        let on = |path: &Path2| far(&Path2::Poly(points.clone()), path.at(0.5)) < 0.02;
        if held.len() > 3 {
            left.retain(|(own, path, _)| *own != ink || !on(path));
            out.extend(extent(&held).map(|own| (ink, Path2::Poly(points), own.low)));
        } else {
            out.extend(held.into_iter().filter_map(|path| {
                let low = extent([&path])?.low;
                Some((ink, path, low))
            }));
        }
    }
    out
}

pub(super) fn things(seen: &Seen) -> Vec<Thing> {
    let scale = seen.scale;
    let low = seen.view.area.low;
    let place = |path: &Path2| scaled(path, low, scale);
    let mut out: Vec<Thing> = Vec::new();
    if let Some(ring) = seen.outline() {
        out.push(Thing {
            name: "outline".to_owned(),
            ink: Ink::Outline,
            body: Body::Outline(ring.paths.iter().map(place).collect()),
            text: String::new(),
            on: Vec::new(),
        });
    }
    let centers = seen.view.centers.iter().map(|path| (Ink::Center, path));
    let strokes = seen
        .view
        .strokes
        .iter()
        .map(|stroke| (stroke.ink, &stroke.path));
    let mut rows: Vec<(Ink, Path2, P2)> = strokes
        .chain(centers)
        .map(|(ink, path)| (ink, place(path)))
        .filter_map(|(ink, path)| {
            let low = extent([&path])?.low;
            Some((ink, path, low))
        })
        .collect();
    rows = threaded(rows, 0.03 * seen.wide().hypot(seen.high()));
    let rank = |value: f64| (value * 100.0).round();
    rows.sort_by(|a, b| {
        rank(a.2.y)
            .total_cmp(&rank(b.2.y))
            .then(rank(a.2.x).total_cmp(&rank(b.2.x)))
    });
    for (ink, path, _) in rows {
        let known = out
            .iter()
            .any(|thing| thing.ink == ink && thing.body == Body::Path(path.clone()));
        if !known {
            out.push(Thing {
                name: named(&out, kind(ink, &path)),
                ink,
                body: Body::Path(path),
                text: String::new(),
                on: Vec::new(),
            });
        }
    }
    out
}

pub(crate) fn scaled(path: &Path2, low: P2, scale: f64) -> Path2 {
    let go = |p: P2| P2::new((p.x - low.x) * scale, (p.y - low.y) * scale);
    match moved(path, &go, Hand::Same) {
        Path2::Arc {
            center,
            radius,
            from,
            sweep,
        } => Path2::Arc {
            center,
            radius: radius * scale,
            from,
            sweep,
        },
        other => other,
    }
}

fn under(seen: &Seen, p: P2) -> Option<String> {
    let reach = (0.01 * seen.wide().hypot(seen.high())).max(0.05);
    seen.things
        .iter()
        .filter(|thing| thing.solid())
        .map(|thing| (thing, thing.far(p)))
        .filter(|(_, far)| *far < reach)
        .min_by(|a, b| {
            let rank = |one: &(&Thing, f64)| ((one.1 * 100.0).round(), one.0.ink == Ink::Center);
            let (a, b) = (rank(a), rank(b));
            a.0.total_cmp(&b.0).then(a.1.cmp(&b.1))
        })
        .map(|(thing, _)| thing.name.clone())
}

pub(crate) fn level(path: &Path2, p: P2, way: P2) -> Option<(f64, f64, f64)> {
    let side = way.left();
    let (off, level) = match path {
        Path2::Line(a, b) if a.way(*b).dot(way).abs() < 0.02 => {
            let (low, high) = (side.dot(*a), side.dot(*b));
            let gap = (low.min(high) - side.dot(p)).max(side.dot(p) - low.max(high));
            (gap.max(0.0), way.dot(*a))
        }
        Path2::Line(a, b) => {
            let end = if a.to(p) < b.to(p) { a } else { b };
            (side.dot(*end) - side.dot(p), way.dot(*end))
        }
        Path2::Arc { center, radius, .. } => {
            let spots = [
                path.at(0.0),
                path.at(1.0),
                *center,
                center.along(way, *radius),
                center.along(way, -radius),
            ];
            let far = |spot: &P2| (way.dot(*spot) - way.dot(p)).abs();
            let best = spots.into_iter().min_by(|a, b| far(a).total_cmp(&far(b)))?;
            (side.dot(best) - side.dot(p), way.dot(best))
        }
        _ => return None,
    };
    Some((off.abs(), (level - way.dot(p)).abs(), level))
}

fn measured(seen: &Seen, p: P2, way: P2) -> Option<String> {
    let mut best: Option<((f64, u8), &str)> = None;
    for thing in &seen.things {
        let Body::Path(path) = &thing.body else {
            continue;
        };
        let Some((off, _, _)) = level(path, p, way).filter(|own| own.1 < 0.02) else {
            continue;
        };
        let square = match path {
            Path2::Line(a, b) => a.way(*b).dot(way).abs() < 0.02,
            _ => true,
        };
        let rank = (
            (off * 100.0).round(),
            u8::from(!square) * 2 + u8::from(thing.ink == Ink::Center),
        );
        let first = best.is_none_or(|old| rank.1 / 2 < old.0.1 / 2)
            || best.is_some_and(|old| rank.1 / 2 == old.0.1 / 2 && rank < old.0);
        if first {
            best = Some((rank, &thing.name));
        }
    }
    best.map(|(_, name)| name.to_owned())
}

pub(super) fn size(seen: &mut Seen, mark: &Mark) {
    let spots: Vec<P2> = mark.spots.iter().map(|spot| seen.local(*spot)).collect();
    let mut on: Vec<String> = Vec::new();
    for spot in &spots {
        let name = match mark.kind {
            Kind::Along(turn) => measured(seen, *spot, P2::new(turn.cos(), turn.sin())),
            _ => under(seen, *spot),
        };
        if let Some(name) = name.filter(|name| !on.contains(name)) {
            on.push(name);
        }
    }
    let value = if mark.kind == Kind::Angle {
        mark.value
    } else {
        mark.value * seen.scale
    };
    let thing = Thing {
        name: named(&seen.things, "size"),
        ink: Ink::Dim,
        body: Body::Size {
            kind: mark.kind,
            value,
            stated: stated(&mark.text),
            spots,
        },
        text: mark.text.clone(),
        on,
    };
    seen.things.push(thing);
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Note {
    Pointed,
    Loose,
}

pub(super) fn note(seen: &mut Seen, text: &str, at: P2, kind: Note) {
    let pointed = kind == Note::Pointed;
    let at = seen.local(at);
    let on = if pointed { under(seen, at) } else { None };
    let thing = Thing {
        name: named(&seen.things, "note"),
        ink: Ink::Text,
        body: Body::Note { at, pointed },
        text: text.to_owned(),
        on: on.into_iter().collect(),
    };
    seen.things.push(thing);
}
