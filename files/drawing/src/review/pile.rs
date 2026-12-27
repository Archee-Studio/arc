use std::collections::HashMap;
use std::f64::consts::TAU;

use acadrust::CadDocument;
use arc_cad::{Ink, P2, Path2};

use super::{Finding, Sure};
use crate::page::{Page, Seen};
use crate::plot::piled;
use crate::ring::{Area, area};

const CHAIN: usize = 4;
const SOME: usize = 2;
const MANY: usize = 4;
const TURN: f64 = 0.1;
const STEP: f64 = TAU / 180.0;
const SET: &str = "give every sheet its own place in the model space; from a design, `arc render FILE.arcl --part a,b --to dxf,pdf -o set.dxf` does it";

struct Edge {
    room: Area,
    ends: Option<[P2; 2]>,
    legs: Vec<(P2, P2)>,
}

fn legs(path: &Path2) -> Vec<(P2, P2)> {
    let count = match path {
        Path2::Line(..) => 1,
        Path2::Arc { sweep, .. } => (1..=180)
            .find(|count| f64::from(*count) * STEP >= sweep.abs())
            .unwrap_or(180),
        _ => 90,
    };
    let at = |step: i32| path.at(f64::from(step) / f64::from(count));
    (0..count).map(|step| (at(step), at(step + 1))).collect()
}

fn edges(seen: &Seen) -> Vec<Edge> {
    let bold = seen
        .view
        .strokes
        .iter()
        .filter(|stroke| stroke.ink == Ink::Outline);
    let made = bold.filter_map(|stroke| {
        let path = &stroke.path;
        Some(Edge {
            room: area(path)?,
            ends: (!path.closed()).then(|| [path.at(0.0), path.at(1.0)]),
            legs: legs(path),
        })
    });
    made.collect()
}

fn root(owner: &[usize], mut at: usize) -> usize {
    while let Some(next) = owner.get(at).copied().filter(|next| *next != at) {
        at = next;
    }
    at
}

fn chained(edges: &[Edge], slack: f64) -> Vec<bool> {
    let mut owner: Vec<usize> = (0..edges.len()).collect();
    let mut ends: Vec<(P2, usize)> = Vec::new();
    for (index, edge) in edges.iter().enumerate() {
        ends.extend(edge.ends.iter().flatten().map(|end| (*end, index)));
    }
    ends.sort_by(|a, b| a.0.x.total_cmp(&b.0.x));
    for (at, (end, index)) in ends.iter().enumerate() {
        let near = ends.iter().skip(at + 1);
        for (_, other) in near
            .take_while(|(own, _)| own.x - end.x <= slack)
            .filter(|(own, _)| own.to(*end) <= slack)
        {
            let (a, b) = (root(&owner, *index), root(&owner, *other));
            if let Some(slot) = owner.get_mut(a) {
                *slot = b;
            }
        }
    }
    let mut sizes: HashMap<usize, usize> = HashMap::new();
    for index in 0..edges.len() {
        *sizes.entry(root(&owner, index)).or_default() += 1;
    }
    let whole = |index: usize| {
        sizes
            .get(&root(&owner, index))
            .is_some_and(|own| *own >= CHAIN)
    };
    edges
        .iter()
        .enumerate()
        .map(|(index, edge)| edge.ends.is_none() || whole(index))
        .collect()
}

fn met((a, b): (P2, P2), (c, d): (P2, P2)) -> Option<P2> {
    let (one, two) = (P2::new(b.x - a.x, b.y - a.y), P2::new(d.x - c.x, d.y - c.y));
    let turn = one.x.mul_add(two.y, -(one.y * two.x));
    if turn.abs() < TURN * a.to(b) * c.to(d) || turn == 0.0 {
        return None;
    }
    let gap = P2::new(c.x - a.x, c.y - a.y);
    let along = gap.x.mul_add(two.y, -(gap.y * two.x)) / turn;
    let across = gap.x.mul_add(one.y, -(gap.y * one.x)) / turn;
    let inside = |part: f64| (0.0..=1.0).contains(&part);
    (inside(along) && inside(across)).then(|| a.mix(b, along))
}

fn crossing(one: &Edge, two: &Edge, slack: f64) -> Option<P2> {
    let near = |edge: &Edge, room: Area| -> Vec<(P2, P2)> {
        let legs = edge.legs.iter().copied();
        legs.filter(|(a, b)| Area::around([*a, *b]).is_some_and(|own| own.meets(room, 0.0)))
            .collect()
    };
    let clear = |edge: &Edge, at: P2| {
        let mut ends = edge.ends.iter().flatten();
        ends.all(|end| end.to(at) > slack)
    };
    let (mine, others) = (near(one, two.room), near(two, one.room));
    mine.iter()
        .flat_map(|a| others.iter().filter_map(|b| met(*a, *b)))
        .find(|at| clear(one, *at) && clear(two, *at))
}

fn crossings(seen: &Seen) -> Vec<P2> {
    let slack = (5e-4 * seen.view.area.wide().hypot(seen.view.area.high())).max(0.05);
    let all = edges(seen);
    let mut held: Vec<Edge> = all
        .iter()
        .zip(chained(&all, slack))
        .filter(|(_, whole)| *whole)
        .map(|(edge, _)| Edge {
            room: edge.room,
            ends: edge.ends,
            legs: edge.legs.clone(),
        })
        .collect();
    held.sort_by(|a, b| a.room.low.x.total_cmp(&b.room.low.x));
    let mut out = Vec::new();
    for (index, one) in held.iter().enumerate() {
        let others = held.iter().skip(index + 1);
        out.extend(
            others
                .take_while(|two| two.room.low.x <= one.room.high.x)
                .filter(|two| two.room.meets(one.room, 0.0))
                .filter_map(|two| crossing(one, two, slack)),
        );
    }
    out
}

pub(super) fn check(page: &Page, out: &mut Vec<Finding>) {
    for (_, seen) in page.real() {
        let found = crossings(seen);
        let Some(first) = found.first().filter(|_| found.len() >= SOME) else {
            continue;
        };
        let sure = if found.len() >= MANY {
            Sure::Measured
        } else {
            Sure::Likely
        };
        let say = format!(
            "visible outlines cross each other at {} places: different views or sheets are drawn on top of each other",
            found.len()
        );
        out.push(Finding {
            view: seen.name.clone(),
            ..Finding::sheet(
                "overlap",
                sure,
                Some(seen.local(*first)),
                say,
                SET.to_owned(),
            )
        });
    }
}

pub(super) fn printed(doc: &CadDocument, out: &mut Vec<Finding>) {
    let names = piled(doc);
    if names.len() > 1 {
        let say = format!(
            "the sheets {} show the same place of the model, so each prints the lines of the others",
            names.join(", ")
        );
        out.push(Finding::sheet(
            "overlap",
            Sure::Likely,
            None,
            say,
            SET.to_owned(),
        ));
    }
}

#[cfg(test)]
#[path = "pile.test.rs"]
mod tests;
