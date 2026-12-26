use std::collections::{BTreeMap, BTreeSet};

use acadrust::{CadDocument, Handle};
use arc_geom::Point;
use arc_geom::sheet::{Item, Mark};
use arc_syntax::Lines as _;

use super::called::{Called, Lies};
use super::flat::Flat;
use super::gather::Met;
use super::joined::{Joined, holds, joined, smallest};
use super::teeth::{Cut, Section, edged, section_at, section_near};
use super::{Parts, Rolled, Row, plain, toothed};
use crate::label::{Balloon, Line, labels};

const JOINED: f64 = 0.05;
const DOT: f64 = 0.5;
const TURNS: u8 = 4;

#[derive(Clone, Debug, PartialEq)]
pub struct Numbered {
    pub number: usize,
    pub name: String,
    height: f64,
    at: [f64; 2],
    owner: String,
    ink: Vec<String>,
    tips: Vec<[f64; 2]>,
    twins: Vec<(usize, [f64; 2])>,
}

pub(super) struct Seen<'a> {
    pub(super) items: &'a [Item],
    pub(super) all: &'a [Flat],
    pub(super) cuts: &'a [Cut],
    pub(super) found: &'a [Rolled],
    pub(super) rows: &'a [Row],
    pub(super) named: &'a BTreeSet<&'a str>,
}

struct Aim<'a> {
    skip: &'a [&'a str],
    sets: &'a [Joined],
    tips: &'a [[f64; 2]],
}

pub(super) enum Hit {
    Told(String, Met, Vec<String>),
    Section(Row),
    Beside(Row),
    Block(String, String),
    Joined(Option<(String, String)>, String, Met),
    Line(String),
}

impl Hit {
    pub(super) const fn met(&self) -> Option<&Met> {
        match self {
            Self::Told(_, met, _) | Self::Joined(_, _, met) => Some(met),
            Self::Section(_) | Self::Beside(_) | Self::Block(..) | Self::Line(_) => None,
        }
    }

    fn what(&self, parts: &Parts, owner: Option<usize>) -> String {
        match self {
            Self::Told(what, ..) => what.clone(),
            Self::Section(row) => format!("{}, {}", parts.said(&row.handles), row.hatched(parts)),
            Self::Beside(row) if let Some(owner) = owner => format!(
                "just outside the hatched part {}, which number {owner} points into; its own lines were not told apart",
                row.place()
            ),
            Self::Beside(row) => format!(
                "just outside the hatched part {}, a part of its own or that one: {}",
                row.place(),
                parts.said(&row.handles)
            ),
            Self::Block(name, handle) => format!("block {handle} {name:?}"),
            Self::Joined(None, own, _) => own.clone(),
            Self::Joined(Some((name, handle)), own, _) => {
                format!("in block {handle} {name:?}, {own}")
            }
            Self::Line(handle) => format!("beside {handle}"),
        }
    }
}

pub(super) type Seat = ([f64; 2], Option<Hit>);

pub(super) struct Aimed<'a> {
    sets: Vec<Joined>,
    hits: Vec<(&'a Numbered, Vec<Seat>)>,
}

impl Aimed<'_> {
    pub(super) fn rows(&self) -> impl Iterator<Item = &Row> {
        let hits = self.hits.iter().flat_map(|(_, seats)| seats);
        hits.filter_map(|(_, hit)| match hit {
            Some(Hit::Section(row) | Hit::Beside(row)) => Some(row),
            _ => None,
        })
    }

    pub(super) fn sets(&self) -> impl Iterator<Item = &[String]> {
        self.rows().map(|row| row.handles.as_slice())
    }

    pub(super) fn called(&self) -> Vec<Called> {
        let seats = self
            .hits
            .iter()
            .flat_map(|(own, seats)| seats.iter().map(move |seat| (own, seat)));
        let called = seats.map(|(own, (at, hit))| {
            let (lies, handles) = match hit {
                Some(Hit::Section(row)) => (Lies::Inside, row.handles.clone()),
                Some(Hit::Beside(row)) => (Lies::Beside, row.handles.clone()),
                Some(Hit::Told(_, _, handles)) => (Lies::Inside, handles.clone()),
                Some(Hit::Block(..) | Hit::Joined(..) | Hit::Line(_)) | None => {
                    (Lies::Inside, Vec::new())
                }
            };
            Called {
                number: own.number,
                name: own.name.clone(),
                at: *at,
                lies,
                handles,
            }
        });
        let empty = |own: &Numbered, number: usize, at: [f64; 2]| Called {
            number,
            name: own.name.clone(),
            at,
            lies: Lies::Inside,
            handles: Vec::new(),
        };
        let lost = self.hits.iter().flat_map(|(own, seats)| {
            let here = seats.is_empty().then_some((own.number, own.at));
            let all = here.into_iter().chain(own.twins.iter().copied());
            all.map(|(number, at)| empty(own, number, at))
        });
        called.chain(lost).collect()
    }
}

fn hex(handle: Handle) -> String {
    format!("{:X}", handle.value())
}

fn free(own: &Balloon, height: f64) -> Vec<[f64; 2]> {
    let shelf = |x: f64, y: f64| {
        (x - own.at.x).abs() <= height.mul_add(0.2, own.half)
            && (y - own.at.y).abs() <= height * 0.3
    };
    let tips = own.tips.iter().filter(|tip| !shelf(tip.x, tip.y));
    tips.map(|tip| [tip.x, tip.y]).collect()
}

#[must_use]
pub fn numbered(doc: &CadDocument) -> Vec<Numbered> {
    let found = labels(doc);
    let model = doc.block_records.iter().find(|own| own.is_model_space());
    let model = model.map(|own| own.handle);
    let pointed = |number: usize| {
        let mut own = found.balloons.iter();
        own.any(|own| Some(own.owner) == model && own.number == number)
    };
    let mut out: Vec<Numbered> = found
        .balloons
        .iter()
        .filter(|own| Some(own.owner) == model)
        .map(|own| Numbered {
            number: own.number,
            name: {
                let rows = found.list.iter().filter(|line| line.number == own.number);
                let mut names: Vec<String> = rows.map(Line::name).collect();
                names.dedup();
                names.join(" or ")
            },
            height: own.height,
            at: [own.at.x, own.at.y],
            owner: hex(own.key()),
            ink: own
                .body
                .iter()
                .copied()
                .chain(own.wires.iter().map(|wire| wire.handle))
                .map(hex)
                .collect(),
            tips: free(own, own.height),
            twins: {
                let mine = found.list.iter().filter(|line| line.number == own.number);
                let mine: Vec<String> = mine.map(|line| line.name().to_lowercase()).collect();
                let rest = found.list.iter().filter(|line| !pointed(line.number));
                rest.filter(|line| mine.contains(&line.name().to_lowercase()))
                    .map(|line| (line.number, [line.at.x, line.at.y]))
                    .collect()
            },
        })
        .collect();
    out.sort_by_key(|own| own.number);
    out
}

fn apart([ax, ay]: [f64; 2], [bx, by]: [f64; 2]) -> f64 {
    (ax - bx).hypot(ay - by)
}

fn beside([x, y]: [f64; 2], a: Point, b: Point) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let size = dx.mul_add(dx, dy * dy);
    let part = if size > 0.0 {
        ((x - a.x).mul_add(dx, (y - a.y) * dy) / size).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (x - dx.mul_add(part, a.x)).hypot(y - dy.mul_add(part, a.y))
}

fn off(spot: [f64; 2], own: &Flat) -> Option<f64> {
    if let Some((centre, radius)) = own.round() {
        return Some((apart(spot, [centre.x, centre.y]) - radius).abs());
    }
    let next = own.points.iter().skip(1);
    let sides = own.points.iter().zip(next);
    sides
        .map(|(a, b)| beside(spot, *a, *b))
        .min_by(f64::total_cmp)
}

impl Seen<'_> {
    fn known(&self, seats: &[Seat]) -> bool {
        let named = |own: &str| self.named.contains(own);
        let all = seats.iter().all(|(_, hit)| match hit {
            Some(Hit::Section(row) | Hit::Beside(row)) => {
                !row.handles.is_empty() && row.handles.iter().all(|own| named(own))
            }
            Some(Hit::Joined(_, _, met)) => met.flats.iter().all(|at| {
                let flat = self.all.get(*at);
                flat.is_some_and(|own| named(&own.handle) || named(self.handle(own.top)))
            }),
            Some(Hit::Block(_, own) | Hit::Line(own)) => named(own),
            Some(Hit::Told(..)) | None => false,
        });
        all && !seats.is_empty()
    }

    fn handle(&self, top: usize) -> &str {
        self.items
            .get(top)
            .map_or("", |item| item.look.handle.as_str())
    }

    fn dot(&self, own: &Flat, height: f64) -> Option<[f64; 2]> {
        let item = self.items.get(own.top)?;
        let solid = matches!(&item.mark, Mark::Hatch(fill) if fill.solid);
        let [x0, y0, x1, y1] = own.area();
        let small = (x1 - x0).max(y1 - y0) <= height * DOT;
        (solid && small && !own.nested).then(|| [f64::midpoint(x0, x1), f64::midpoint(y0, y1)])
    }

    fn dotted(&self, own: &Flat, height: f64) -> bool {
        let Some((a, b)) = own.ends().filter(|_| !own.nested) else {
            return false;
        };
        let slack = height * JOINED;
        self.all.iter().any(|flat| {
            let [x0, y0, x1, y1] = flat.area();
            let within = |p: Point| {
                p.x >= x0 - slack && p.x <= x1 + slack && p.y >= y0 - slack && p.y <= y1 + slack
            };
            (within(a) || within(b)) && self.dot(flat, height).is_some()
        })
    }

    fn followed(&self, own: &Numbered, tip: [f64; 2]) -> [f64; 2] {
        let near = |flat: &Flat| {
            let ends = flat.ends().map(|(a, b)| [[a.x, a.y], [b.x, b.y]]);
            ends.is_some_and(|ends| {
                ends.iter()
                    .any(|end| apart(*end, tip) <= own.height * JOINED)
            })
        };
        let inner: Vec<&Flat> = self
            .all
            .iter()
            .filter(|flat| {
                if flat.nested {
                    self.handle(flat.top) == own.owner
                } else {
                    near(flat) && self.dotted(flat, own.height)
                }
            })
            .collect();
        let slack = own.height * JOINED;
        let mut spot = tip;
        for _ in 0..TURNS {
            let next = inner.iter().filter_map(|flat| flat.ends());
            let next = next
                .flat_map(|(a, b)| [([a.x, a.y], [b.x, b.y]), ([b.x, b.y], [a.x, a.y])])
                .find(|(near, far)| {
                    apart(*near, spot) <= slack && apart(*far, own.at) > apart(spot, own.at) + slack
                });
            let Some((_, far)) = next else { break };
            spot = far;
        }
        let round = inner.iter().filter(|flat| flat.ends().is_none());
        let dot = round
            .map(|flat| {
                let [x0, y0, x1, y1] = flat.area();
                [f64::midpoint(x0, x1), f64::midpoint(y0, y1)]
            })
            .find(|middle| apart(*middle, spot) <= own.height * 0.6);
        dot.unwrap_or(spot)
    }

    fn block(&self, spot: [f64; 2], skip: &[&str], least: f64) -> Option<(f64, usize)> {
        let mut areas: BTreeMap<usize, [f64; 4]> = BTreeMap::new();
        for flat in self.all.iter().filter(|flat| flat.nested) {
            let [x0, y0, x1, y1] = flat.area();
            let own = areas.entry(flat.top).or_insert([x0, y0, x1, y1]);
            *own = [
                own[0].min(x0),
                own[1].min(y0),
                own[2].max(x1),
                own[3].max(y1),
            ];
        }
        let [x, y] = spot;
        areas
            .into_iter()
            .filter(|(top, [x0, y0, x1, y1])| {
                x >= *x0
                    && x <= *x1
                    && y >= *y0
                    && y <= *y1
                    && (x1 - x0).max(y1 - y0) > least
                    && !skip.contains(&self.handle(*top))
            })
            .map(|(top, [x0, y0, x1, y1])| ((x1 - x0) * (y1 - y0), top))
            .min_by(|a, b| a.0.total_cmp(&b.0))
    }

    fn hit(&self, spot: [f64; 2], aim: &Aim<'_>, own: &Numbered) -> Option<Hit> {
        let Aim { skip, sets, tips } = *aim;
        let height = own.height;
        if let Some(own) = self
            .found
            .iter()
            .find(|own| own.frame.holds(&own.ring, spot))
        {
            let [x, y] = own.at.map(plain);
            let met = Met {
                edges: own.frame.edges(&own.ring),
                axis: own.frame.axis(),
                ..Met::default()
            };
            let what = format!("the {} centred {x},{y}", own.about);
            return Some(Hit::Told(what, met, own.handles.clone()));
        }
        let section = section_at(self.cuts, self.all, spot, tips);
        let block = self.block(spot, skip, height);
        match (section, block) {
            (Some((size, _)), Some((less, top))) if less < size => {
                self.placed(top, spot, sets, height)
            }
            (Some((_, own)), _) => Some(self.cut(&own)),
            (None, Some((_, top))) => self.placed(top, spot, sets, height),
            (None, None) => {
                let outline = smallest(sets, self.all, (None, own.height), spot)
                    .filter(|found| !holds(found.area, own.at));
                if let Some(found) = outline {
                    if let Some(own) = self.missed(found, spot, height, tips) {
                        return Some(Hit::Beside(Row::of(self.items, self.all, &own)));
                    }
                    return Some(Hit::Joined(
                        None,
                        self.gathered(sets, found, spot),
                        self.met(sets, found, spot),
                    ));
                }
                let loose = self.all.iter().filter(|flat| !flat.nested);
                let near = loose.filter_map(|flat| Some((off(spot, flat)?, flat)));
                let mut near: Vec<(f64, &Flat)> = near.filter(|(gap, _)| *gap <= height).collect();
                near.sort_by(|a, b| a.0.total_cmp(&b.0));
                let mut near = near.into_iter().map(|(_, flat)| flat).filter(|flat| {
                    !skip.contains(&self.handle(flat.top))
                        && self.dot(flat, height).is_none()
                        && !self.dotted(flat, height)
                });
                near.next()
                    .map(|flat| Hit::Line(self.handle(flat.top).to_owned()))
            }
        }
    }

    fn cut(&self, own: &Section) -> Hit {
        let own = Row::of(self.items, self.all, own);
        if let Some(row) = self.rows.iter().find(|row| row.same(&own)) {
            let what = format!("the {} {}", toothed(), own.place());
            Hit::Told(what, own.met(), row.handles.clone())
        } else {
            Hit::Section(own)
        }
    }

    fn missed(
        &self,
        own: &Joined,
        spot: [f64; 2],
        height: f64,
        tips: &[[f64; 2]],
    ) -> Option<Section> {
        let flats: Vec<&Flat> = own
            .flats
            .iter()
            .filter_map(|at| self.all.get(*at))
            .collect();
        if edged(self.cuts, &flats) == 0 || own.face(self.all, spot).is_some() {
            return None;
        }
        section_near(self.cuts, self.all, (spot, height), tips)
    }

    fn placed(&self, top: usize, spot: [f64; 2], sets: &[Joined], height: f64) -> Option<Hit> {
        let item = self.items.get(top)?;
        let Mark::Insert(placed) = &item.mark else {
            return None;
        };
        let block = (placed.block.clone(), item.look.handle.clone());
        Some(match smallest(sets, self.all, (Some(top), height), spot) {
            Some(own) => Hit::Joined(
                Some(block),
                self.gathered(sets, own, spot),
                self.met(sets, own, spot),
            ),
            None => Hit::Block(block.0, block.1),
        })
    }

    pub(super) fn aimed<'n>(&self, numbers: &'n [Numbered]) -> Aimed<'n> {
        let skip: Vec<&str> = numbers
            .iter()
            .flat_map(|own| own.ink.iter().map(String::as_str))
            .collect();
        let sets = joined(self.all, &skip);
        let spots: Vec<(&Numbered, Vec<[f64; 2]>)> = numbers
            .iter()
            .map(|own| {
                let tips = own.tips.iter().map(|tip| self.followed(own, *tip));
                (own, tips.collect())
            })
            .collect();
        let tips: Vec<[f64; 2]> = spots.iter().flat_map(|own| own.1.clone()).collect();
        let aim = Aim {
            skip: &skip,
            sets: &sets,
            tips: &tips,
        };
        let mut hits: Vec<(&Numbered, Vec<Seat>)> = spots
            .into_iter()
            .map(|(own, spots)| {
                let hit = |spot| (spot, self.hit(spot, &aim, own));
                (own, spots.into_iter().map(hit).collect())
            })
            .collect();
        super::settle::settle(&mut hits);
        Aimed { sets, hits }
    }

    pub(super) fn told(&self, out: &mut String, aimed: &Aimed<'_>, parts: &Parts) {
        let bodies = self.bodies(&aimed.sets, &aimed.hits);
        self.numbers(out, aimed, parts, &bodies);
        super::views::told(out, self.all, &bodies);
    }

    fn numbers(
        &self,
        out: &mut String,
        aimed: &Aimed<'_>,
        parts: &Parts,
        bodies: &[super::mate::Body],
    ) {
        let Aimed { hits, .. } = aimed;
        if hits.iter().all(|(_, seats)| self.known(seats)) {
            return;
        }
        out.line(format_args!(
            "numbers on the sheet, {}, their names in the parts list, and what each points at:",
            hits.len()
        ));
        let owner = |hit: &Hit| {
            let Hit::Beside(row) = hit else { return None };
            let inside = |seat: &Seat| match &seat.1 {
                Some(Hit::Section(own)) => own.handles == row.handles,
                Some(Hit::Told(_, _, own)) => *own == row.handles,
                _ => false,
            };
            let own = hits.iter().find(|(_, seats)| seats.iter().any(inside))?;
            Some(own.0.number)
        };
        let mut users: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for (own, found) in hits {
            for hit in found.iter().filter_map(|(_, hit)| hit.as_ref()) {
                let held = users.entry(hit.what(parts, owner(hit))).or_default();
                if !held.contains(&own.number) {
                    held.push(own.number);
                }
            }
        }
        let others = |what: &str, own: usize| {
            let more = users.get(what).into_iter().flatten();
            let more: Vec<String> = more
                .filter(|number| **number != own)
                .map(ToString::to_string)
                .collect();
            if more.is_empty() {
                String::new()
            } else {
                format!(" (also pointed at by {})", more.join(", "))
            }
        };
        for (own, found) in hits {
            let (number, name) = (own.number, &own.name);
            let lead = match found.as_slice() {
                [(spot, Some(hit @ Hit::Section(row)))] => {
                    Some((spot, hit, &row.handles, row.hatched(parts)))
                }
                [(spot, Some(hit @ Hit::Told(what, _, held)))] => {
                    Some((spot, hit, held, what.clone()))
                }
                _ => None,
            };
            if let Some((spot, hit, held, what)) = lead {
                let [x, y] = spot.map(plain);
                let (held, more) = (parts.said(held), others(&hit.what(parts, None), number));
                out.line(format_args!(
                    " {held}{more}: {number} {name:?} at {x},{y}, {what}"
                ));
                continue;
            }
            let said: Vec<String> = found
                .iter()
                .map(|(spot, hit)| {
                    let [x, y] = spot.map(plain);
                    let Some(hit) = hit else {
                        return format!("at {x},{y}, nothing found there");
                    };
                    let what = hit.what(parts, owner(hit));
                    format!("at {x},{y}, {what}{}", others(&what, number))
                })
                .collect();
            out.line(format_args!(" {number} {name:?} {}", said.join("; ")));
        }
        super::mate::told(out, bodies, self.items);
    }
}

#[cfg(test)]
#[path = "point.test.rs"]
mod tests;
