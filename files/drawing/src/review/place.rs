use arc_cad::{Ink, P2, Path2};

use super::call::{around, touched};
use super::look::{Axis, CLOSE, Call, Look, Round, same, shared};
use super::value::{Sort, read};
use super::{Finding, Sure, even};
use crate::ink::Kind;
use crate::page::short;

#[derive(Default)]
pub(super) struct Web {
    spots: Vec<f64>,
    over: Vec<usize>,
}

impl Web {
    fn node(&mut self, at: f64) -> usize {
        if let Some(found) = self.spots.iter().position(|own| same(*own, at)) {
            return found;
        }
        self.spots.push(at);
        self.over.push(self.over.len());
        self.over.len() - 1
    }

    fn root(&self, mut own: usize) -> usize {
        while let Some(next) = self.over.get(own).copied().filter(|next| *next != own) {
            own = next;
        }
        own
    }

    pub(super) fn tie(&mut self, a: f64, b: f64) {
        let (a, b) = (self.node(a), self.node(b));
        let (a, b) = (self.root(a), self.root(b));
        if let Some(slot) = self.over.get_mut(a) {
            *slot = b;
        }
    }

    fn tied(&mut self, a: f64, b: f64) -> bool {
        let (a, b) = (self.node(a), self.node(b));
        self.root(a) == self.root(b)
    }
}

fn across(looks: &[Look<'_>], index: usize, round: &Round) -> bool {
    let Some(look) = looks.get(index) else {
        return false;
    };
    looks.iter().enumerate().any(|(other, own)| {
        own.sizes.iter().any(|size| {
            let plain = size
                .said
                .of(Sort::Plain)
                .any(|value| value.fits(2.0 * round.r) || value.fits(round.r));
            plain
                && Axis::BOTH.into_iter().any(|axis| {
                    let at = axis.of(round.at);
                    let edge = |spot: &P2| same((axis.of(*spot) - at).abs(), round.r);
                    let heart = |spot: &P2| same(axis.of(*spot), at);
                    let held = size.axis().is_none_or(|own| own == axis)
                        && size.spots.iter().any(edge)
                        && size.spots.iter().all(|spot| edge(spot) || heart(spot));
                    held && (other == index || shared(look, own, axis).is_some())
                })
        })
    })
}

fn given(looks: &[Look<'_>], index: usize, round: &Round) -> bool {
    let d = 2.0 * round.r;
    let fillet = fillet(looks, index, round);
    let fits = |sort: Sort, value: &super::value::Value| match sort {
        Sort::Radius if fillet => false,
        Sort::Radius => value.fits(round.r),
        Sort::Thread => d > 0.7 * value.size && d < 1.02 * value.size,
        _ => value.fits(d) || value.fits(round.r),
    };
    looks.iter().any(|look| {
        let calls = look.calls.iter().map(|call| &call.said);
        let sizes = look.sizes.iter().map(|size| &size.said);
        let sizes = sizes.flat_map(|said| &said.values);
        calls
            .flat_map(|said| &said.values)
            .chain(sizes.filter(|value| value.sort != Sort::Plain))
            .any(|value| fits(value.sort, value))
    }) || across(looks, index, round)
}

fn fillet(looks: &[Look<'_>], index: usize, round: &Round) -> bool {
    let Some(look) = looks.get(index) else {
        return false;
    };
    let touches = |call: &Call| {
        call.pointed
            && call.said.of(Sort::Radius).any(|value| value.fits(round.r))
            && touched(look, call.at)
                .iter()
                .any(|own| own.whole && same(own.r, round.r))
    };
    round.whole
        && !look.edged(round)
        && looks
            .iter()
            .flat_map(|own| &own.rounds)
            .any(|own| !own.whole && own.ink == Ink::Outline && same(own.r, round.r))
        && !look.calls.iter().any(touches)
}

fn spoked(look: &Look<'_>, ring: &Round) -> bool {
    look.sizes.iter().any(|size| {
        let [a, b] = size.spots.as_slice() else {
            return false;
        };
        let reaches = |hub: &P2, end: &P2| hub.to(ring.at) < CLOSE && same(end.to(ring.at), ring.r);
        matches!(size.kind, Kind::Along(_))
            && same(size.real, ring.r)
            && size.said.values.iter().any(|value| value.fits(ring.r))
            && (reaches(a, b) || reaches(b, a))
    })
}

fn noted(look: &Look<'_>, round: &Round) -> bool {
    let off = |own: &Round| own.at.to(round.at) < CLOSE && same(own.r, round.r);
    if look
        .sizes
        .iter()
        .any(|size| around(look, size).is_some_and(off))
    {
        return true;
    }
    look.calls.iter().filter(|call| call.pointed).any(|call| {
        let near = touched(look, call.at);
        let fits = |value: &super::value::Value| {
            near.iter()
                .any(|own| value.fits(own.r) || value.fits(2.0 * own.r))
        };
        let mut shape = call
            .said
            .values
            .iter()
            .filter(|own| own.sort != Sort::Plain);
        let wrong = shape.clone().next().is_some() && !shape.any(fits);
        wrong
            && near
                .iter()
                .any(|own| own.at.to(round.at) < CLOSE && same(own.r, round.r))
    })
}

struct Plan<'l> {
    looks: &'l [Look<'l>],
    words: &'l [String],
    slack: &'l [String],
    many: bool,
}

impl Plan<'_> {
    fn span(&self, index: usize, axis: Axis) -> f64 {
        self.looks.get(index).map_or(0.0, |look| look.span(axis))
    }

    fn plain(&self, index: usize, axis: Axis) -> Web {
        let mut web = Web::default();
        let Some(first) = self.looks.get(index) else {
            return web;
        };
        for (other, look) in self.looks.iter().enumerate() {
            let by = if other == index {
                0.0
            } else {
                match shared(first, look, axis) {
                    Some(by) => by,
                    None => continue,
                }
            };
            self.ties(other, look, axis, by, &mut web);
        }
        web
    }

    fn web(&self, index: usize, axis: Axis) -> Web {
        let mut web = self.plain(index, axis);
        if let Some(look) = self.looks.get(index) {
            Self::mirror(look, axis, &mut web);
        }
        web
    }

    fn ties(&self, index: usize, look: &Look<'_>, axis: Axis, by: f64, web: &mut Web) {
        for size in &look.sizes {
            let ends: Vec<f64> = size.spots.iter().map(|spot| axis.of(*spot) + by).collect();
            let [a, b] = ends.as_slice() else { continue };
            let along = match size.kind {
                Kind::Along(_) => size.axis().is_none_or(|own| own == axis),
                Kind::Angle => true,
                _ => false,
            };
            if along && !same(*a, *b) {
                web.tie(*a, *b);
                web.tie(*a, f64::midpoint(*a, *b));
            }
        }
        for round in &look.rounds {
            let at = axis.of(round.at) + by;
            if round.ink != Ink::Center && given(self.looks, index, round) {
                web.tie(at, at - round.r);
                web.tie(at, at + round.r);
            }
        }
    }

    fn mirror(look: &Look<'_>, axis: Axis, web: &mut Web) {
        let wide = look.span(axis);
        let middle = wide / 2.0;
        let lined = even::lined(look, axis, middle);
        let levels = look.levels(axis);
        let even = levels.iter().all(|own| {
            let twin = wide - own;
            levels.iter().any(|other| (other - twin).abs() < CLOSE)
        });
        if lined || even {
            web.tie(0.0, middle);
            web.tie(wide, middle);
            even::edges(look, axis, web);
        }
        for own in levels.iter().filter(|_| even) {
            if web.tied(*own, wide - own) {
                web.tie(*own, middle);
            }
        }
    }

    fn rings(&self, index: usize, hole: &Round) -> bool {
        let Some(look) = self.looks.get(index) else {
            return false;
        };
        look.rounds.iter().any(|own| {
            own.ink == Ink::Center
                && own.r > 2.0 * CLOSE
                && (own.at.to(hole.at) - own.r).abs() < CLOSE
        })
    }

    fn pitch(&self, look: &Look<'_>, index: usize, out: &mut Vec<Finding>) {
        let rings = look.rounds.iter().filter(|own| {
            own.ink == Ink::Center
                && own.whole
                && !given(self.looks, index, own)
                && !noted(look, own)
                && !spoked(look, own)
        });
        for ring in rings {
            let on = look
                .holes()
                .filter(|own| (own.at.to(ring.at) - ring.r).abs() < CLOSE)
                .count();
            if on < 3 {
                continue;
            }
            let wide = short(2.0 * ring.r);
            let say =
                format!("no size gives the circle the {on} holes sit on; drawn \u{2300}{wide}");
            let fix = format!("add \"\u{2300}{wide}\" with an arrow to it");
            let at = P2::new(ring.at.x + ring.r, ring.at.y);
            out.push(Finding::new("no size", Sure::Measured, look, at, say, fix));
        }
    }

    fn sloped(&self, index: usize, hole: &Round) -> bool {
        let Some(look) = self.looks.get(index) else {
            return false;
        };
        let calls = self.looks.iter().flat_map(|look| &look.calls);
        let steps: Vec<f64> = calls
            .flat_map(|call| call.said.of(Sort::Plain))
            .map(|own| own.size)
            .collect();
        let cut = look.rounds.iter().any(|own| {
            matches!(own.ink, Ink::Outline | Ink::Hidden)
                && own.most()
                && own.at.to(hole.at) < CLOSE
                && given(self.looks, index, own)
                && steps.iter().any(|by| same((own.r - hole.r).abs(), *by))
        });
        cut || self.looks.iter().enumerate().any(|(other, own)| {
            let shares = |axis: &Axis| other != index && shared(look, own, *axis).is_some();
            let axis = Axis::BOTH.into_iter().find(shares);
            axis.is_some_and(|axis| {
                let at = axis.of(hole.at);
                own.lines.iter().any(|(_, path)| {
                    let Path2::Line(a, b) = path else {
                        return false;
                    };
                    let slant = !same(a.x, b.x) && !same(a.y, b.y);
                    let ends = |end: &P2| same((axis.of(*end) - at).abs(), hole.r);
                    slant && (ends(a) || ends(b))
                })
            })
        })
    }

    fn holes(&self, index: usize, out: &mut Vec<Finding>) {
        let Some(look) = self.looks.get(index) else {
            return;
        };
        let holes: Vec<&Round> = look
            .holes()
            .filter(|round| round.ink == Ink::Outline)
            .collect();
        let arcs = look
            .rounds
            .iter()
            .filter(|own| !own.whole && own.ink == Ink::Outline && own.most());
        let mut bare: Vec<f64> = Vec::new();
        for hole in holes.iter().copied().chain(arcs) {
            let outer = same(2.0 * hole.r, look.span(Axis::X));
            if given(self.looks, index, hole)
                || noted(look, hole)
                || self.sloped(index, hole)
                || bare.iter().any(|own| same(*own, hole.r))
                || outer
            {
                continue;
            }
            bare.push(hole.r);
            let many = look
                .rounds
                .iter()
                .filter(|own| own.whole == hole.whole && own.ink == hole.ink && same(own.r, hole.r))
                .count();
            let word = if hole.whole { "circle" } else { "arc" };
            let what = if many == 1 {
                format!("this {word}")
            } else {
                format!("these {many} {word}s")
            };
            let say = format!(
                "no size gives the diameter of {what}; drawn \u{2300}{}",
                short(2.0 * hole.r)
            );
            let fix = format!(
                "add \"\u{2300}{}\" with an arrow to it",
                short(2.0 * hole.r)
            );
            out.push(Finding::new(
                "no size",
                Sure::Measured,
                look,
                hole.at,
                say,
                fix,
            ));
        }
        self.pitch(look, index, out);
        for axis in Axis::BOTH {
            self.placed(index, axis, &holes, out);
        }
    }

    fn turned(&self, index: usize, axis: Axis, at: f64) -> bool {
        let Some(look) = self.looks.get(index) else {
            return false;
        };
        let (cross, wide) = (axis.other(), look.span(axis));
        let bridged = |own: &Look<'_>| {
            self.looks.iter().any(|front| {
                shared(front, look, cross).is_some() && shared(front, own, axis).is_some()
            })
        };
        let looks = self.looks.iter().enumerate();
        let mut looks = looks
            .filter(|(other, own)| *other != index && same(own.span(cross), wide) && bridged(own));
        looks.any(|(other, _)| {
            let mut web = self.web(other, cross);
            [at, wide - at]
                .into_iter()
                .any(|spot| web.tied(0.0, spot) || web.tied(wide, spot))
        })
    }

    fn placed(&self, index: usize, axis: Axis, holes: &[&Round], out: &mut Vec<Finding>) {
        let Some(look) = self.looks.get(index) else {
            return;
        };
        let mut web = self.web(index, axis);
        let ends = [0.0, look.span(axis)];
        let mut lost: Vec<(f64, Vec<&Round>)> = Vec::new();
        for hole in holes {
            let at = axis.of(hole.at);
            let tied = ends.iter().any(|end| web.tied(*end, at));
            let ring = self.rings(index, hole);
            if tied || ring || self.turned(index, axis, at) {
                continue;
            }
            match lost.iter_mut().find(|own| same(own.0, at)) {
                Some(own) => own.1.push(hole),
                None => lost.push((at, vec![hole])),
            }
        }
        for (at, group) in lost {
            let Some(first) = group.first() else { continue };
            let twin = holes.iter().any(|own| {
                let other = axis.of(own.at);
                let facing = same(other, look.span(axis) - at)
                    || same(axis.other().of(own.at), axis.other().of(first.at))
                        && even::lined(look, axis, f64::midpoint(at, other));
                facing && same(own.r, first.r) && ends.iter().any(|end| web.tied(*end, other))
            });
            let sure = if twin { Sure::Likely } else { Sure::Measured };
            let what = if group.len() == 1 { "hole" } else { "holes" };
            let word = if axis == Axis::X { "across" } else { "up" };
            let say = format!(
                "no size says where the \u{2300}{} {what} at {} = {} sits {word} the part",
                short(2.0 * first.r),
                axis.word(),
                short(at)
            );
            let fix = format!(
                "add a size from an edge, or from a hole that has one; {} is drawn from the low edge",
                short(at)
            );
            out.push(Finding::new("no place", sure, look, first.at, say, fix));
        }
    }

    fn written(&self, real: f64) -> bool {
        self.words.iter().any(|text| {
            let number = text
                .split_once(". ")
                .filter(|(head, _)| !head.is_empty() && head.chars().all(|c| c.is_ascii_digit()));
            let text = number.map_or(text.as_str(), |(_, rest)| rest);
            read(text).values.iter().any(|own| own.fits(real))
        })
    }

    fn whole(&self, out: &mut Vec<Finding>) {
        let mut told: Vec<f64> = Vec::new();
        for (index, look) in self.looks.iter().enumerate() {
            if self.looks.len() > 1 && look.pictorial() {
                continue;
            }
            for axis in Axis::BOTH {
                let wide = look.span(axis);
                let first = !self
                    .looks
                    .iter()
                    .take(index)
                    .any(|own| shared(own, look, axis).is_some());
                if !first || told.iter().any(|own| same(*own, wide)) {
                    continue;
                }
                let tied = |own: usize| self.plain(own, axis).tied(0.0, self.span(own, axis));
                let mut web = self.plain(index, axis);
                let sums = web.tied(0.0, wide) || self.written(wide) || self.elsewhere(index, wide);
                let near = look
                    .sizes
                    .iter()
                    .any(|size| size.axis() == Some(axis) && size.real > 0.97 * wide);
                if sums
                    || self.slack.iter().any(|own| own == look.name())
                    || near
                    || self.many && even::carried(self.looks, index, axis, &tied)
                    || !(self.flat(look, axis)
                        || look.ends(axis, &|round| given(self.looks, index, round)))
                {
                    continue;
                }
                told.push(wide);
                let word = if axis == Axis::X { "wide" } else { "high" };
                let say = format!(
                    "no size, sum of sizes or note gives how {word} {} is; drawn {}",
                    look.name(),
                    short(wide)
                );
                let fix = format!("add the size {} across {}", short(wide), look.name());
                let at = match axis {
                    Axis::X => P2::new(wide / 2.0, 0.0),
                    Axis::Y => P2::new(0.0, wide / 2.0),
                };
                out.push(Finding::new("no size", Sure::Measured, look, at, say, fix));
            }
        }
    }

    fn elsewhere(&self, index: usize, wide: f64) -> bool {
        self.looks.iter().enumerate().any(|(other, look)| {
            other != index
                && Axis::BOTH.into_iter().any(|axis| {
                    same(look.span(axis), wide) && self.plain(other, axis).tied(0.0, wide)
                })
        })
    }

    fn flat(&self, look: &Look<'_>, axis: Axis) -> bool {
        let wide = look.span(axis);
        let walls = look.walls(axis);
        let bold = |level: f64| {
            walls
                .iter()
                .any(|wall| wall.ink == Ink::Outline && same(wall.at, level))
        };
        bold(0.0) && bold(wide)
    }
}

pub(super) fn check(
    looks: &[Look<'_>],
    words: &[String],
    slack: &[String],
    out: &mut Vec<Finding>,
) {
    let plan = Plan {
        looks,
        words,
        slack,
        many: false,
    };
    for index in 0..looks.len() {
        plan.holes(index, out);
    }
    plan.whole(out);
}

pub(super) fn overall(
    looks: &[Look<'_>],
    words: &[String],
    slack: &[String],
    out: &mut Vec<Finding>,
) {
    let plan = Plan {
        looks,
        words,
        slack,
        many: true,
    };
    plan.whole(out);
}

pub(super) fn single(looks: &[Look<'_>], words: &[String], out: &mut Vec<Finding>) {
    let [look] = looks else { return };
    let round = look
        .sizes
        .iter()
        .any(|size| size.axis().is_some() && size.said.of(Sort::Round).next().is_some());
    let thick = words.iter().any(|text| {
        let low = text.to_lowercase();
        let named = [
            "thick", "thk", "t=", "t =", "s=", "s =", "\u{3b4}", "sheet ", "plate ",
        ];
        named.iter().any(|word| low.contains(word)) && !read(text).values.is_empty()
    });
    if round || thick || look.seen.view.axial() || look.cut() {
        return;
    }
    let say = "this is the only view, and no note gives the thickness".to_owned();
    let fix = "add a side view, or a note such as \"thickness 8\"".to_owned();
    out.push(Finding::new(
        "no size",
        Sure::Measured,
        look,
        P2::default(),
        say,
        fix,
    ));
}
