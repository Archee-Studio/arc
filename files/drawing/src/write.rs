use std::collections::BTreeMap;

use arc_cad::{P2, Path2};

use crate::ink::Size;
use crate::ring::Ring;

const SNAP: f64 = 1.5e-4;
const LOOSE: f64 = 0.006;
const SMOOTH: f64 = 0.02;

#[derive(Clone, Debug, Default)]
pub(crate) struct Pen {
    sizes: Vec<(f64, f64)>,
    fits: Vec<(f64, String)>,
    plain: Vec<f64>,
    names: [Vec<(f64, String)>; 2],
}

fn rounded(value: f64, digits: usize) -> f64 {
    format!("{value:.digits$}").parse().unwrap_or(value)
}

fn digits(value: f64) -> usize {
    (0..3)
        .find(|digits| (rounded(value, *digits) - value).abs() < SNAP)
        .unwrap_or(3)
}

pub(crate) fn number(value: f64) -> String {
    let value = if value.abs() < SNAP { 0.0 } else { value };
    let text = format!("{value:.*}", digits(value));
    if text.trim_start_matches(['-', '0', '.']).is_empty() {
        "0".to_owned()
    } else {
        text
    }
}

fn labelled(text: &str) -> Option<(f64, &str)> {
    let from = text.find(|c: char| c.is_ascii_digit())?;
    let text = text.get(from..)?;
    let text = match text.split_once("x ") {
        Some((count, rest)) if count.chars().all(|c| c.is_ascii_digit()) => {
            rest.get(rest.find(|c: char| c.is_ascii_digit())?..)?
        }
        _ => text,
    };
    let end = text
        .find(|c: char| !c.is_ascii_digit() && c != '.')
        .unwrap_or(text.len());
    Some((text.get(..end)?.parse().ok()?, text.get(end..)?.trim()))
}

fn fit(text: &str) -> bool {
    text.split('/').all(|one| {
        let letters = one.trim_end_matches(|c: char| c.is_ascii_digit());
        (1..=2).contains(&letters.len())
            && letters.len() < one.len()
            && letters.chars().all(|c| c.is_ascii_alphabetic())
    })
}

impl Pen {
    pub(crate) fn new(sizes: &[Size]) -> Self {
        let mut pen = Self::default();
        for size in sizes {
            let Some((shown, rest)) = labelled(&size.text) else {
                continue;
            };
            if (shown - size.value).abs() < LOOSE {
                pen.sizes.push((size.value, shown));
            }
            if !size.text.contains('\u{2300}') {
                continue;
            }
            if fit(rest) {
                pen.fits.push((shown, rest.to_owned()));
            } else {
                pen.plain.push(shown);
            }
        }
        pen
    }

    pub(crate) fn size(&self, value: f64) -> String {
        let close = self
            .sizes
            .iter()
            .filter(|(real, _)| (real - value).abs() < 1e-3)
            .min_by(|a, b| (a.0 - value).abs().total_cmp(&(b.0 - value).abs()));
        let value = match close {
            Some((_, shown)) if digits(value) > 2 => *shown,
            _ => value,
        };
        format!("{} mm", number(value))
    }

    pub(crate) fn about(&self, value: f64) -> String {
        let near = rounded(value, 1);
        self.size(if (near - value).abs() < 2e-3 {
            near
        } else {
            value
        })
    }

    pub(crate) fn across(&self, value: f64) -> String {
        let near = |known: f64| (known - value).abs() < LOOSE;
        let found = self.fits.iter().find(|(known, _)| near(*known));
        let size = self.size(value);
        match found {
            Some((_, fit)) if !self.plain.iter().any(|known| near(*known)) => {
                format!("{size} {fit}")
            }
            _ => size,
        }
    }

    pub(crate) fn place(&self, p: P2) -> String {
        let (r, angle) = (p.x.hypot(p.y), p.y.atan2(p.x).to_degrees());
        let rough = digits(p.x).max(digits(p.y)) > 2;
        if rough && digits(r) < 3 && digits(angle) < 2 {
            return format!("polar({}, {} deg)", self.size(r), number(angle));
        }
        format!("[{}, {}]", self.size(p.x), self.size(p.y))
    }

    pub(crate) fn with(&self, names: [Vec<(f64, String)>; 2]) -> Self {
        Self {
            names,
            ..self.clone()
        }
    }

    pub(crate) fn corner(&self, p: P2) -> String {
        let [across, up] = &self.names;
        let say = |names: &[(f64, String)], value: f64| {
            let known = names.iter().find(|(own, _)| (own - value).abs() < SNAP);
            known.map_or_else(|| self.size(value), |(_, name)| name.clone())
        };
        format!("{}, {}", say(across, p.x), say(up, p.y))
    }
}

pub(crate) fn turn(a: P2, b: P2) -> f64 {
    a.x.mul_add(b.y, -(a.y * b.x)).atan2(a.dot(b))
}

fn way(path: &Path2, angle: f64) -> P2 {
    match path {
        Path2::Arc { sweep, .. } => {
            let sign = sweep.signum();
            P2::new(-angle.sin() * sign, angle.cos() * sign)
        }
        other => other.at(0.0).way(other.at(1.0)),
    }
}

pub(crate) fn leave(path: &Path2) -> P2 {
    way(
        path,
        if let Path2::Arc { from, .. } = path {
            *from
        } else {
            0.0
        },
    )
}

pub(crate) fn arrive(path: &Path2) -> P2 {
    let angle = if let Path2::Arc { from, sweep, .. } = path {
        from + sweep
    } else {
        0.0
    };
    way(path, angle)
}

#[derive(Clone, Copy, PartialEq)]
enum Role {
    Skip,
    Line,
    Disc,
    Link,
    Corner,
}

#[derive(Debug)]
pub(crate) struct Listed {
    pub(crate) items: Vec<String>,
    pub(crate) sides: BTreeMap<usize, (usize, P2)>,
}

struct Walk<'r> {
    paths: &'r [Path2],
    roles: Vec<Role>,
    turns: Vec<f64>,
}

impl Walk<'_> {
    fn around(&self, index: usize) -> (usize, usize) {
        let count = self.paths.len();
        ((index + count - 1) % count, (index + 1) % count)
    }

    fn role(&self, index: usize) -> Role {
        self.roles.get(index).copied().unwrap_or(Role::Skip)
    }

    fn smooth(&self, index: usize) -> bool {
        self.turns
            .get(index)
            .is_some_and(|turn| turn.abs() < SMOOTH)
    }

    fn straight(&self, index: usize) -> bool {
        matches!(self.paths.get(index), Some(Path2::Line(..)))
    }

    fn give(&mut self, index: usize, role: Role) {
        if let Some(own) = self.roles.get_mut(index) {
            *own = role;
        }
    }

    fn sort(&mut self) {
        for index in 0..self.paths.len() {
            let (before, after) = self.around(index);
            let Some(Path2::Arc { sweep, center, .. }) = self.paths.get(index) else {
                continue;
            };
            let joined = self.smooth(before) && self.smooth(index) && before != after;
            let between = self.straight(before) && self.straight(after);
            let loose = cost(&[*center]) > 11;
            let role = if joined && between && sweep.abs() < 3.0 {
                Role::Corner
            } else if joined && loose && sweep.abs() < 3.0 && self.role(before) != Role::Link {
                Role::Link
            } else {
                Role::Disc
            };
            self.give(index, role);
        }
        if self.role(0) == Role::Link && self.role(self.paths.len() - 1) == Role::Link {
            self.give(0, Role::Disc);
        }
        for _ in 0..2 {
            for index in 0..self.paths.len() {
                if !self.straight(index) {
                    continue;
                }
                let (before, after) = self.around(index);
                let free = |other: usize, joint: usize| match self.role(other) {
                    Role::Link => false,
                    Role::Disc => self.smooth(joint),
                    _ => true,
                };
                let role = if free(before, before) && free(after, index) {
                    Role::Skip
                } else {
                    Role::Line
                };
                self.give(index, role);
            }
            for index in 0..self.paths.len() {
                let (before, after) = self.around(index);
                let firm = [before, after]
                    .iter()
                    .any(|other| self.role(*other) == Role::Line);
                if self.role(index) == Role::Corner && firm {
                    self.give(index, Role::Disc);
                }
            }
        }
    }

    fn link(&self, index: usize, pen: &Pen) -> String {
        let (_, after) = self.around(index);
        if self.role(after) == Role::Link
            && let Some(Path2::Arc { radius, sweep, .. }) = self.paths.get(after)
        {
            let word = if *sweep < 0.0 { "fillet" } else { "round" };
            return format!(", {word} = {}", pen.size(*radius));
        }
        if self.smooth(index) || (self.straight(index) && self.straight(after)) {
            return String::new();
        }
        let sharp = self.turns.get(index).copied().unwrap_or(0.0);
        let word = if sharp < 0.0 { "fillet" } else { "round" };
        format!(", {word} = 0 mm")
    }
}

fn meet(a: &Path2, b: &Path2) -> Option<P2> {
    let (p, one) = (a.at(0.0), leave(a));
    let (q, two) = (b.at(0.0), leave(b));
    let cross = one.left().dot(two);
    (cross.abs() > 1e-9).then(|| {
        let gap = P2::new(q.x - p.x, q.y - p.y);
        p.along(one, two.left().dot(gap) / two.left().dot(one))
    })
}

pub(crate) fn list(ring: &Ring, pen: &Pen) -> Listed {
    let mut out = Listed {
        items: Vec::new(),
        sides: BTreeMap::new(),
    };
    if let Some((at, r)) = ring.disc() {
        out.items
            .push(format!("{{ at = {}, r = {} }}", pen.place(at), pen.size(r)));
        return out;
    }
    let paths = &ring.paths;
    let next = paths.iter().cycle().skip(1);
    let turns = paths
        .iter()
        .zip(next)
        .map(|(a, b)| turn(arrive(a), leave(b)))
        .collect();
    let mut walk = Walk {
        paths,
        roles: vec![Role::Skip; paths.len()],
        turns,
    };
    walk.sort();
    for (index, path) in paths.iter().enumerate() {
        let (before, after) = walk.around(index);
        match (walk.role(index), path) {
            (Role::Corner, Path2::Arc { radius, .. }) => {
                let tip = paths.get(before).zip(paths.get(after));
                let tip = tip.and_then(|(a, b)| meet(a, b)).unwrap_or_default();
                let item = format!("[{}, {}]", pen.corner(tip), pen.size(*radius));
                out.items.push(item);
            }
            (
                Role::Disc,
                Path2::Arc {
                    center,
                    radius,
                    sweep,
                    ..
                },
            ) => {
                let hollow = if *sweep < 0.0 { ", hollow = true" } else { "" };
                out.items.push(format!(
                    "{{ at = {}, r = {}{hollow}{} }}",
                    pen.place(*center),
                    pen.size(*radius),
                    walk.link(index, pen)
                ));
            }
            (Role::Line, path) => {
                out.sides.insert(index, (out.items.len() + 1, path.at(0.0)));
                out.items.push(format!(
                    "{{ from = [{}], to = [{}]{} }}",
                    pen.corner(path.at(0.0)),
                    pen.corner(path.at(1.0)),
                    walk.link(index, pen)
                ));
            }
            _ => {}
        }
        if walk.role(index) == Role::Skip {
            let tip = match paths.get(before) {
                Some(_) if walk.role(before) == Role::Corner => {
                    let (far, _) = walk.around(before);
                    paths.get(far).and_then(|one| meet(one, path))
                }
                _ => None,
            };
            let start = tip.unwrap_or_else(|| path.at(0.0));
            out.sides.insert(index, (out.items.len(), start));
        }
        if walk.straight(index) && walk.straight(after) {
            out.items.push(format!("[{}]", pen.corner(path.at(1.0))));
        }
    }
    let count = out.items.len();
    for side in out.sides.values_mut().filter(|side| side.0 == 0) {
        side.0 = count;
    }
    out
}

fn held(p: P2, beside: &[&Path2]) -> P2 {
    if digits(p.x).max(digits(p.y)) < 3 {
        return p;
    }
    let near = P2::new(rounded(p.x, 3), rounded(p.y, 3));
    let inside = |spot: &P2| {
        beside.iter().all(|path| match path {
            Path2::Arc { center, radius, .. } => {
                let center = P2::new(rounded(center.x, 3), rounded(center.y, 3));
                center.to(*spot) <= rounded(*radius, 3)
            }
            _ => true,
        })
    };
    let steps = [0.0, 0.001, -0.001, 0.002, -0.002];
    let choices = steps
        .iter()
        .flat_map(|x| steps.iter().map(move |y| near.shift(*x, *y)));
    choices
        .filter(inside)
        .min_by(|a, b| a.to(p).total_cmp(&b.to(p)))
        .unwrap_or(near)
}

pub(crate) fn trail(paths: &[Path2], pen: &Pen) -> String {
    let mut items = Vec::new();
    if let Some(first) = paths.first() {
        items.push(format!("[{}]", pen.corner(held(first.at(0.0), &[first]))));
    }
    let next = paths.iter().skip(1).map(Some).chain([None]);
    for (path, next) in paths.iter().zip(next) {
        if let Path2::Arc {
            center,
            radius,
            sweep,
            ..
        } = path
        {
            let hollow = if *sweep < 0.0 { ", hollow = true" } else { "" };
            items.push(format!(
                "{{ at = {}, r = {}{hollow}, fillet = 0 mm }}",
                pen.place(*center),
                pen.size(*radius)
            ));
        }
        let beside: Vec<&Path2> = std::iter::once(path).chain(next).collect();
        items.push(format!("[{}]", pen.corner(held(path.at(1.0), &beside))));
    }
    items.join(", ")
}

pub(crate) fn cost(points: &[P2]) -> usize {
    points
        .iter()
        .map(|p| {
            let polar = digits(p.x.hypot(p.y)) + digits(p.y.atan2(p.x).to_degrees());
            let flat = digits(p.x) + digits(p.y);
            let zero = usize::from(p.x.abs() > SNAP) + usize::from(p.y.abs() > SNAP);
            4 * flat.min(polar + 1) + zero
        })
        .sum()
}

pub(crate) fn wrapped(items: &[String]) -> String {
    let whole = items.join(", ");
    if whole.len() < 80 {
        return format!("[{whole}]");
    }
    let mut lines: Vec<String> = Vec::new();
    for item in items {
        match lines.last_mut() {
            Some(line) if line.len() + item.len() < 88 && item.starts_with('[') => {
                line.push_str(", ");
                line.push_str(item);
            }
            _ => lines.push(format!("    {item}")),
        }
    }
    format!("[\n{}\n  ]", lines.join(",\n"))
}
