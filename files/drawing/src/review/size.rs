use std::collections::VecDeque;

use arc_cad::{Ink, P2, Path2};

use super::blend::{Blend, blends};
use super::look::{Axis, CLOSE, Look, Size, same, shared};
use super::part::fitted;
use super::value::Sort;
use super::{Finding, Sure};
use crate::ink::Kind;
use crate::page::{Page, level, short};

fn agrees(size: &Size, look: &Look<'_>) -> bool {
    let values = &size.said.values;
    if values.is_empty() {
        return true;
    }
    let real = size.real;
    let axis = size.axis();
    let centred = axis.is_some_and(|axis| {
        look.lines.iter().any(|(ink, path)| {
            *ink == Ink::Center
                && same(axis.of(path.at(0.0)), axis.of(path.at(1.0)))
                && size
                    .spots
                    .iter()
                    .any(|spot| same(axis.of(*spot), axis.of(path.at(0.0))))
        })
    });
    let half = centred && size.said.of(Sort::Round).any(|own| own.fits(2.0 * real));
    let product = size.said.count.is_some_and(|count| {
        let count = f64::from(u32::try_from(count).unwrap_or(1));
        values
            .iter()
            .any(|own| (own.size * count - real).abs() < 0.02 * real.max(1.0) / 2.0)
    });
    half || product || values.iter().any(|own| own.fits(real))
}

fn chain(look: &Look<'_>, wrong: &Size) -> Option<(f64, String)> {
    let axis = wrong.axis()?;
    let from = axis.of(*wrong.spots.first()?);
    let goal = axis.of(*wrong.spots.last()?);
    let steps: Vec<(f64, f64, f64)> = look
        .sizes
        .iter()
        .filter(|own| own.name != wrong.name && own.axis() == Some(axis) && agrees(own, look))
        .filter_map(|own| {
            let (a, b) = (axis.of(*own.spots.first()?), axis.of(*own.spots.last()?));
            let value = own.said.values.iter().find(|one| one.fits(own.real))?.size;
            Some((a.min(b), a.max(b), value))
        })
        .collect();
    let mut queue = VecDeque::from([(from, 0.0_f64, String::new())]);
    let mut seen = vec![from];
    while let Some((at, sum, text)) = queue.pop_front() {
        if same(at, goal) {
            return (!text.is_empty()).then_some((sum, text));
        }
        for (low, high, value) in &steps {
            let (next, sign) = if same(*low, at) {
                (*high, 1.0_f64)
            } else if same(*high, at) {
                (*low, -1.0)
            } else {
                continue;
            };
            if seen.iter().any(|known| same(*known, next)) {
                continue;
            }
            seen.push(next);
            let toward = if goal < from { -sign } else { sign };
            let mark = match (text.is_empty(), toward > 0.0) {
                (true, true) => "",
                (true, false) => "-",
                (false, true) => " + ",
                (false, false) => " - ",
            };
            let text = format!("{text}{mark}{}", short(*value));
            queue.push_back((next, toward.mul_add(*value, sum), text));
        }
    }
    None
}

fn unit(kind: Kind) -> &'static str {
    if kind == Kind::Angle { " deg" } else { " mm" }
}

pub(super) fn wrong(looks: &[Look<'_>], out: &mut Vec<Finding>) {
    for look in looks {
        for size in &look.sizes {
            if agrees(size, look) {
                continue;
            }
            let Some(value) = size.said.values.first() else {
                continue;
            };
            let real = short(size.real);
            let mut say = format!(
                "\"{}\" is written where {real}{} is drawn",
                size.text.replace('\n', " "),
                unit(size.kind)
            );
            let mut fix = format!(
                "write {real}, or move the lines if {} is meant",
                short(value.size)
            );
            if let Some((sum, text)) = chain(look, size) {
                say = format!("{say}; the other sizes give {text} = {}", short(sum));
                fix = format!("write {real}; the lines and the other sizes agree on it");
            }
            out.push(
                Finding::new("size", Sure::Measured, look, size.middle(), say, fix).on(&size.name),
            );
        }
    }
}

pub(super) fn loose(page: &Page, looks: &[Look<'_>], out: &mut Vec<Finding>) {
    for look in looks {
        let blends = blends(look);
        for size in &look.sizes {
            let Kind::Along(turn) = size.kind else {
                continue;
            };
            let way = P2::new(turn.cos(), turn.sin());
            let meets = |spot: &P2| {
                let off = |path: &Path2| level(path, *spot, way).is_some_and(|own| own.1 < 0.02);
                look.lines.iter().any(|(_, path)| off(path))
                    || look
                        .levels(Axis::X)
                        .iter()
                        .any(|own| way.y.abs() < 1e-6 && same(*own, spot.x))
                    || look
                        .levels(Axis::Y)
                        .iter()
                        .any(|own| way.x.abs() < 1e-6 && same(*own, spot.y))
            };
            let marked = |spot: &P2| {
                page.drawing.strokes.iter().any(|stroke| {
                    let Path2::Line(a, b) = &stroke.path else {
                        return false;
                    };
                    let levels = [look.seen.local(*a), look.seen.local(*b)];
                    stroke.ink == Ink::Center
                        && levels.iter().all(|own| same(own.dot(way), spot.dot(way)))
                })
            };
            let sharp = |spot: &P2| {
                let level = |own: &Blend| (own.sharp.dot(way) - spot.dot(way)).abs();
                blends.iter().any(|own| level(own) < CLOSE)
            };
            let held = |spot: &P2| meets(spot) || marked(spot) || sharp(spot);
            if size.spots.iter().all(held) {
                continue;
            }
            let say = format!(
                "\"{}\" has an end that meets no line, centre or corner of the part",
                size.text.replace('\n', " ")
            );
            let fix = "put both ends of the size on the feature it measures".to_owned();
            out.push(
                Finding::new("loose size", Sure::Likely, look, size.middle(), say, fix)
                    .on(&size.name),
            );
        }
    }
}

struct Told<'l> {
    look: &'l Look<'l>,
    size: &'l Size,
    low: f64,
    high: f64,
}

impl Told<'_> {
    fn mates(&self, other: &Told<'_>) -> bool {
        let (one, two) = (self.size.text.trim(), other.size.text.trim());
        let value = |row: &Told<'_>| row.size.said.values.first().map(|own| own.size);
        one != two && fitted(one) && fitted(two) && value(self) == value(other)
    }

    fn twin(&self, other: &Told<'_>, axis: Axis) -> bool {
        if self.look.name() != other.look.name() {
            return same(self.low, 0.0) && same(self.high, self.look.span(axis));
        }
        let across = |row: &Told<'_>| -> Vec<f64> {
            row.size
                .spots
                .iter()
                .map(|spot| axis.other().of(*spot))
                .collect()
        };
        let level = across(self)
            .iter()
            .zip(across(other))
            .all(|(a, b)| same(*a, b));
        level || self.size.said.of(Sort::Round).next().is_none()
    }
}

fn rows<'l>(looks: &'l [Look<'l>], index: usize, axis: Axis) -> Vec<Told<'l>> {
    let Some(first) = looks.get(index) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (other, look) in looks.iter().enumerate().skip(index) {
        let by = if other == index {
            0.0
        } else {
            match shared(first, look, axis) {
                Some(by) => by,
                None => continue,
            }
        };
        for size in look.sizes.iter().filter(|size| size.axis() == Some(axis)) {
            let ends = size.spots.iter().map(|spot| axis.of(*spot) + by);
            let low = ends.clone().fold(f64::INFINITY, f64::min);
            let high = ends.fold(f64::NEG_INFINITY, f64::max);
            if !size.said.aside {
                out.push(Told {
                    look,
                    size,
                    low,
                    high,
                });
            }
        }
    }
    out
}

pub(super) fn twice(looks: &[Look<'_>], out: &mut Vec<Finding>) {
    let mut told: Vec<(String, String)> = Vec::new();
    for index in 0..looks.len() {
        for axis in Axis::BOTH {
            let rows = rows(looks, index, axis);
            for (place, one) in rows.iter().enumerate() {
                let twin = rows.iter().skip(place + 1).find(|two| {
                    same(one.low, two.low)
                        && same(one.high, two.high)
                        && one.twin(two, axis)
                        && !one.mates(two)
                });
                let Some(two) = twin else { continue };
                let name = |row: &Told<'_>| format!("{}.{}", row.look.name(), row.size.name);
                let pair = (name(one), name(two));
                if told.contains(&pair) {
                    continue;
                }
                let first = |row: &Told<'_>| row.size.said.values.first().map(|own| own.size);
                let clash = first(one) != first(two);
                let say = if clash {
                    format!(
                        "the same length is \"{}\" here and \"{}\" at {}",
                        one.size.text, two.size.text, pair.1
                    )
                } else {
                    format!("\"{}\" is given again at {}", one.size.text, pair.1)
                };
                let fix = if clash {
                    format!("keep one; {} mm is drawn", short(one.size.real))
                } else {
                    "keep one, so a later change cannot leave them apart".to_owned()
                };
                told.push(pair);
                out.push(
                    Finding::new(
                        "given twice",
                        Sure::Measured,
                        one.look,
                        one.size.middle(),
                        say,
                        fix,
                    )
                    .on(&one.size.name),
                );
            }
        }
    }
}
