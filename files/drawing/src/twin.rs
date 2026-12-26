use std::path::Path;

use arc_cad::{Ink, P2};

use crate::Broken;
use crate::page::{Page, Seen};
use crate::review::look::{Axis, CLOSE, Look, Round, Wall, looks, same, shared};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Low,
    Middle,
    High,
}

#[derive(Clone, Debug)]
pub struct Twin {
    pub round: usize,
    pub part: Part,
    pub upright: bool,
    pub ends: [[f64; 2]; 2],
}

pub(crate) fn edges(walls: &[Wall], at: f64, r: f64) -> [Vec<&Wall>; 2] {
    [at - r, at + r].map(|level| walls.iter().filter(|wall| same(wall.at, level)).collect())
}

fn solid(wall: &Wall) -> bool {
    matches!(wall.ink, Ink::Outline | Ink::Hidden)
}

fn sheet(seen: &Seen, axis: Axis, wall: &Wall) -> [[f64; 2]; 2] {
    let low = seen.view.area.low;
    [wall.low, wall.high].map(|along| {
        let (x, y) = match axis {
            Axis::X => (wall.at, along),
            Axis::Y => (along, wall.at),
        };
        [low.x + x / seen.scale, low.y + y / seen.scale]
    })
}

fn alone(look: &Look<'_>, round: &Round, axis: Axis, level: f64) -> bool {
    let at = axis.of(round.at);
    !look.rounds.iter().any(|own| {
        let centre = axis.of(own.at);
        let other = !same(centre, at) || !same(own.r, round.r);
        other
            && own.ink != Ink::Center
            && [-own.r, 0.0, own.r]
                .iter()
                .any(|by| same(centre + by, level))
    })
}

fn find(looks: &[Look<'_>], index: usize, centre: P2, r: f64, out: &mut Vec<Twin>) {
    let Some((look, round)) = looks.iter().find_map(|look| {
        let (at, r) = (look.seen.local(centre), r * look.seen.scale);
        let mut own = look.rounds.iter();
        let held =
            own.find(|own| own.at.to(at) < CLOSE && same(own.r, r) && own.ink != Ink::Center);
        held.map(|round| (look, round))
    }) else {
        return;
    };
    for flat in looks.iter().filter(|own| own.name() != look.name()) {
        for axis in Axis::BOTH {
            if shared(look, flat, axis).is_none() {
                continue;
            }
            let at = axis.of(round.at);
            let walls = flat.walls(axis);
            let mut add = |part: Part, wall: &Wall| {
                out.push(Twin {
                    round: index,
                    part,
                    upright: axis == Axis::X,
                    ends: sheet(flat.seen, axis, wall),
                });
            };
            let [low, high] = edges(&walls, at, round.r);
            for (part, level, walls) in [
                (Part::Low, at - round.r, low),
                (Part::High, at + round.r, high),
            ] {
                let free = alone(look, round, axis, level)
                    && !same(level, 0.0)
                    && !same(level, flat.span(axis));
                for wall in walls.into_iter().filter(|wall| free && solid(wall)) {
                    add(part, wall);
                }
            }
            let mut others = look.holes();
            if others.any(|own| same(axis.of(own.at), at) && own.at.to(round.at) > CLOSE) {
                continue;
            }
            let middle = walls.iter().filter(|wall| same(wall.at, at));
            for wall in middle.filter(|wall| wall.ink == Ink::Center) {
                add(Part::Middle, wall);
            }
        }
    }
}

pub fn twins(path: &Path, rounds: &[([f64; 2], f64)]) -> Result<Vec<Twin>, Broken> {
    let page = Page::open(path)?;
    let looks = looks(&page);
    let mut out = Vec::new();
    for (index, ([x, y], r)) in rounds.iter().enumerate() {
        find(&looks, index, P2::new(*x, *y), *r, &mut out);
    }
    Ok(out)
}
