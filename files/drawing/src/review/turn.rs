use arc_cad::Ink;

use super::look::{Axis, CLOSE, Look, same, shared};
use super::{Finding, Sure};
use crate::angle::{sign, written};
use crate::page::Page;
use crate::twin::edges;
use crate::view::Layout;

const fn named(layout: Layout) -> &'static str {
    match layout {
        Layout::First => "first",
        Layout::Third => "third",
    }
}

fn opens(look: &Look<'_>, along: Axis, floor: f64, at: f64, r: f64) -> bool {
    let faces = look.walls(along);
    let mut level = faces.iter().filter(|own| same(own.at, floor));
    level.any(|own| {
        own.ink != Ink::Center
            && ((own.low < at - r - CLOSE && own.high > at - r - CLOSE)
                || (own.high > at + r + CLOSE && own.low < at + r + CLOSE))
    })
}

fn votes(looks: &[Look<'_>]) -> Vec<Layout> {
    let mut out = Vec::new();
    for front in looks {
        for side in looks {
            for across in Axis::BOTH {
                if front.name() == side.name() || shared(side, front, across).is_none() {
                    continue;
                }
                let along = across.other();
                let wide = front.span(along);
                let after = along.of(side.seen.view.area.low) > along.of(front.seen.view.area.low);
                let mut walls = front.walls(across);
                walls.retain(|wall| wall.ink != Ink::Center);
                for hole in side.holes() {
                    let at = across.of(hole.at);
                    if same(2.0 * hole.r, side.span(across)) {
                        continue;
                    }
                    let [low, high] = edges(&walls, at, hole.r);
                    let ([wall], [_]) = (low.as_slice(), high.as_slice()) else {
                        continue;
                    };
                    let (low, high) = (same(wall.low, 0.0), same(wall.high, wide));
                    if low == high {
                        continue;
                    }
                    let floor = if low { wall.high } else { wall.low };
                    if opens(front, along, floor, at, hole.r) {
                        continue;
                    }
                    let others = side
                        .holes()
                        .filter(|own| same(across.of(own.at), at) && same(own.r, hole.r));
                    if others.count() != 1 {
                        continue;
                    }
                    let from_high = high == (hole.ink == Ink::Outline);
                    out.push(if from_high == after {
                        Layout::Third
                    } else {
                        Layout::First
                    });
                }
            }
        }
    }
    out
}

pub(super) fn check(
    page: &Page,
    looks: &[Look<'_>],
    lines: &[String],
    out: &mut Vec<Finding>,
) -> Option<bool> {
    let words = written(lines.iter().map(String::as_str));
    let sign = sign(&page.drawing);
    if let (Some(one), Some(two)) = (words, sign)
        && one != two
    {
        let say = format!(
            "a note says {} angle projection, the symbol is the {} angle one",
            named(one),
            named(two)
        );
        let fix = "use the symbol and the words of one method".to_owned();
        out.push(Finding::sheet("projection", Sure::Measured, None, say, fix));
    }
    let stated = words.or(sign)?;
    let votes = votes(looks);
    let first = *votes.first()?;
    if votes.iter().any(|own| *own != first) {
        return None;
    }
    if first != stated {
        let say = format!(
            "the sheet says {} angle projection, but the views stand as in {} angle: a feature drawn visible sits on the far side",
            named(stated),
            named(first)
        );
        let fix = "move the side view across, or change the projection sign".to_owned();
        out.push(Finding::sheet("projection", Sure::Likely, None, say, fix));
    }
    Some(first == stated)
}
