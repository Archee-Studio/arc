use arc_design::{Design, Node};
use arc_solid::{Body, Box3, V3};

use crate::Cause;
use crate::Problem;
use crate::ask::note::{Note, note};
use crate::body::meet::{Piece, Side, Tie, along, pieces, ties};
use crate::body::seat::{last, size};

const LEAST: f64 = 0.05;
const PART: f64 = 0.5;

struct Held<'p> {
    piece: &'p Piece,
    ties: Vec<(usize, Vec<Tie>)>,
}

fn own(design: &Design, path: &str) -> bool {
    design
        .line(path)
        .is_some_and(|(file, _)| !file.starts_with("std/"))
}

pub(crate) fn hosts(node: &Node) -> Vec<String> {
    let home = node.path.rsplit_once('.').map_or("", |(home, _)| home);
    let each = node.seat.hosts.iter().filter_map(|host| {
        let first = host.split('.').next()?;
        Some(format!("{home}.{first}"))
    });
    each.collect()
}

pub(crate) fn clear(name: &str, (side, gap): (Side, f64)) -> String {
    format!("{} mm clear of {name}.{}", size(gap), side.name())
}

fn least(all: &[Held<'_>], index: usize, path: &str) -> Option<(Side, f64)> {
    let ties = all.get(index)?.ties.iter();
    let gaps = ties
        .filter(|(other, _)| all.get(*other).is_some_and(|held| held.piece.path == path))
        .flat_map(|(_, ties)| ties)
        .filter_map(|tie| match tie {
            Tie::Clear(side, gap) => Some((*side, *gap)),
            _ => None,
        });
    gaps.min_by(|a, b| a.1.total_cmp(&b.1))
}

fn lump(all: &[Held<'_>]) -> Vec<bool> {
    let mut seen = vec![false; all.len()];
    let mut open = vec![0];
    while let Some(index) = open.pop() {
        let Some(slot) = seen.get_mut(index).filter(|slot| !**slot) else {
            continue;
        };
        *slot = true;
        let ties = all.get(index).map_or(&[][..], |held| &held.ties);
        let next = ties
            .iter()
            .filter(|(_, ties)| ties.iter().any(|tie| tie.holds()));
        open.extend(next.map(|(other, _)| *other));
    }
    seen
}

fn near(all: &[Held<'_>], index: usize) -> Option<(usize, Side, f64)> {
    let held = all.get(index)?;
    let faces: Vec<Side> = held
        .ties
        .iter()
        .flat_map(|(_, ties)| ties)
        .filter(|tie| tie.holds())
        .map(|tie| match tie {
            Tie::Face(side) => Some(*side),
            _ => None,
        })
        .collect::<Option<_>>()?;
    let first = *faces.first()?;
    if faces.iter().any(|side| *side != first) {
        return None;
    }
    let gaps = held
        .ties
        .iter()
        .filter_map(|(other, ties)| match ties.as_slice() {
            [Tie::Clear(side, gap)] if side.axis != first.axis => Some((*other, *side, *gap)),
            _ => None,
        });
    let (other, side, gap) = gaps.min_by(|a, b| a.2.total_cmp(&b.2))?;
    let wide = |piece: &Piece| along(piece.span.size(), side.axis);
    let twin = all.get(other)?.piece;
    let alike = (twin.span.size() - held.piece.span.size()).size() < LEAST;
    (!alike && gap > LEAST && gap < PART * wide(held.piece)).then_some((other, side, gap))
}

fn eaten(body: &Body, path: &str) -> Option<String> {
    let home = path.rsplit_once('.')?.0;
    let whole = body
        .leaves
        .iter()
        .find(|leaf| !leaf.cut && leaf.path == path)?;
    let crosses = |cut: &Box3| {
        [V3::X, V3::Y, V3::Z].iter().all(|way| {
            let low = whole.bounds.low.dot(*way).max(cut.low.dot(*way));
            low + LEAST < whole.bounds.high.dot(*way).min(cut.high.dot(*way))
        })
    };
    let cuts = body.leaves.iter().filter(|leaf| leaf.cut);
    cuts.filter(|leaf| crosses(&leaf.bounds)).find_map(|leaf| {
        let rest = leaf.path.strip_prefix(home)?.strip_prefix('.')?;
        rest.split('.').next().map(str::to_owned)
    })
}

pub(crate) fn apart(design: &Design, bodies: &[Body]) -> (Vec<Problem>, Vec<Note>) {
    let mut faults: Vec<Problem> = Vec::new();
    let mut notes: Vec<Note> = Vec::new();
    for body in bodies {
        let pieces = pieces(&design.root, body);
        if pieces.len() < 2 {
            continue;
        }
        let all: Vec<Held<'_>> = pieces
            .iter()
            .enumerate()
            .map(|(index, piece)| Held {
                piece,
                ties: pieces
                    .iter()
                    .enumerate()
                    .filter(|(other, _)| *other != index)
                    .map(|(other, next)| (other, ties(piece, next)))
                    .collect(),
            })
            .collect();
        let joined = lump(&all);
        for (index, held) in all.iter().enumerate() {
            let path = held.piece.path.as_str();
            let known =
                faults.iter().any(|one| one.at == path) || notes.iter().any(|one| one.at == path);
            let Some(node) = design.root.walk().find(|node| node.path == path) else {
                continue;
            };
            if known || !own(design, path) {
                continue;
            }
            let name = last(path);
            let lost = hosts(node).into_iter().find(|host| {
                let there = pieces.iter().any(|piece| piece.path == *host);
                let met = held.ties.iter().any(|(other, ties)| {
                    pieces.get(*other).is_some_and(|piece| piece.path == *host)
                        && ties.iter().any(|tie| tie.holds())
                });
                there && !met
            });
            let mut fault = |message: String, fix: String| {
                let (file, line) = design.line(path).unwrap_or((design.file.as_str(), 1));
                faults.push(Problem {
                    cause: Cause::Clash,
                    file: file.to_owned(),
                    line,
                    at: path.to_owned(),
                    message,
                    fix,
                });
            };
            if lost.is_none() && joined.get(index) == Some(&false) {
                fault(
                    format!("`{name}` touches nothing that holds it, yet its part is one piece"),
                    "join it on a face of its neighbour, without `lift`; if it is a separate thing, make it a part of its own".to_owned(),
                );
                continue;
            }
            if let Some(host) = lost {
                let other = last(&host);
                let gap = least(&all, index, &host);
                let room = gap.map_or_else(String::new, |gap| format!(": {}", clear(other, gap)));
                let message =
                    format!("`{name}` is joined on `{other}` but does not touch it{room}");
                if node.seat.lifted && joined.get(index) != Some(&false) {
                    notes.push(note(
                        design,
                        path,
                        message,
                        "its `lift` holds it off; leave `lift` out to seat it",
                    ));
                } else {
                    let face = gap.map_or_else(
                        || format!("{other}.top"),
                        |(side, _)| format!("{other}.{}", side.name()),
                    );
                    if let Some(hole) = eaten(body, path) {
                        fault(
                            format!("{message} because `{hole}` cuts the rest away"),
                            format!(
                                "a hole cuts every solid of its part; put `{hole}` and the solid it is for in a part of their own"
                            ),
                        );
                        continue;
                    }
                    fault(
                        message,
                        format!(
                            "seat it on the face: `join {name} on {face} {{ ... }}`; to measure from it only, write `from = {other}`"
                        ),
                    );
                }
                continue;
            }
            if let Some((other, side, gap)) = near(&all, index)
                && let Some(other) = pieces.get(other)
            {
                notes.push(note(
                    design,
                    path,
                    format!("`{name}` rests on one face only, {}", clear(last(&other.path), (side, gap))),
                    "if it should touch both, name both faces: `join it on ONE.front, TWO.top { ... }`",
                ));
            }
            if let Some(shift) = node.shifts.iter().find(|shift| shift.middle) {
                notes.push(note(
                    design,
                    path,
                    format!(
                        "`{} = {}` puts `{name}` in the middle",
                        shift.name,
                        arc_design::Value::Number(shift.size.clone())
                    ),
                    "write `centred = true` in its place; the sheet then draws the middle line and no size",
                ));
            }
        }
    }
    (faults, notes)
}
