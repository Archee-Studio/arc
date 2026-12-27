use arc_cad::{Ink, P2, Path2};

use super::look::{Axis, CLOSE, Look, Round, Wall, same, shared};
use super::value::Sort;
use super::{Finding, Sure};
use crate::page::{short, spot};
use crate::twin::edges;

const BLEND: f64 = 0.1;

struct Gap {
    low: f64,
    high: f64,
    known: bool,
    ink: Ink,
    from: f64,
    to: f64,
}

impl Gap {
    fn middle(&self) -> f64 {
        f64::midpoint(self.low, self.high)
    }

    fn wide(&self) -> f64 {
        self.high - self.low
    }
}

fn near(level: f64, levels: &[f64]) -> bool {
    levels.iter().any(|own| same(*own, level))
}

fn gaps(walls: &[Wall], levels: &[f64]) -> Vec<Gap> {
    let mut out: Vec<Gap> = Vec::new();
    for (index, one) in walls.iter().enumerate() {
        for two in walls.iter().skip(index + 1) {
            let level = same(one.low, two.low) && same(one.high, two.high);
            if !level || one.ink != two.ink || same(one.at, two.at) {
                continue;
            }
            let (known, other) = (near(one.at, levels), near(two.at, levels));
            if known && other {
                continue;
            }
            out.push(Gap {
                low: one.at.min(two.at),
                high: one.at.max(two.at),
                known: known || other,
                ink: one.ink,
                from: one.low,
                to: one.high,
            });
        }
    }
    out
}

fn place(axis: Axis, along: f64, across: f64) -> P2 {
    match axis {
        Axis::X => P2::new(along, across),
        Axis::Y => P2::new(across, along),
    }
}

struct Sides<'l> {
    round: &'l Look<'l>,
    flat: &'l Look<'l>,
    axis: Axis,
    walls: Vec<Wall>,
}

impl Sides<'_> {
    fn shown(&self, hole: &Round) -> bool {
        let at = self.axis.of(hole.at);
        let edge = |level: f64| same(level, 0.0) || same(level, self.flat.span(self.axis));
        let [low, high] = edges(&self.walls, at, hole.r);
        (!low.is_empty() || edge(at - hole.r)) && (!high.is_empty() || edge(at + hole.r))
            || self.coned(hole)
    }

    fn coned(&self, hole: &Round) -> bool {
        let at = self.axis.of(hole.at);
        let slopes: Vec<(f64, f64)> = self
            .flat
            .lines
            .iter()
            .filter(|(ink, _)| *ink != Ink::Center)
            .filter_map(|(_, path)| match path {
                Path2::Line(a, b) => Some((self.axis.of(*a) - at, self.axis.of(*b) - at)),
                _ => None,
            })
            .filter(|(a, b)| !same(*a, *b))
            .flat_map(|(a, b)| [(a, b), (b, a)])
            .filter(|(a, _)| same(a.abs(), hole.r))
            .collect();
        slopes.iter().any(|one| {
            let mut twins = slopes.iter();
            twins.any(|two| same(one.0, -two.0) && same(one.1, -two.1))
        })
    }

    fn threads(&self) -> Vec<f64> {
        let calls = [self.round, self.flat]
            .into_iter()
            .flat_map(|own| &own.calls);
        let sizes: Vec<f64> = calls
            .flat_map(|call| call.said.of(Sort::Thread))
            .map(|value| value.size / 2.0)
            .collect();
        let near = |r: f64, hole: &Round| hole.r > 0.7 * r && hole.r < 1.02 * r;
        let holes = self.round.rounds.iter();
        holes
            .filter(|hole| matches!(hole.ink, Ink::Outline | Ink::Hidden) && hole.most())
            .flat_map(|hole| {
                let at = self.axis.of(hole.at);
                let own = sizes.iter().filter(move |r| near(**r, hole));
                own.flat_map(move |r| [at - r, at + r])
            })
            .collect()
    }

    fn centred(&self, level: f64) -> bool {
        self.flat.lines.iter().any(|(ink, path)| {
            *ink == Ink::Center
                && same(self.axis.of(path.at(0.0)), level)
                && same(self.axis.of(path.at(1.0)), level)
        })
    }

    fn told(&self, hole: &Round, say: &str, fix: String) -> Finding {
        let say = format!(
            "\u{2300}{} in {} {say}",
            short(2.0 * hole.r),
            self.round.name()
        );
        Finding::new(
            "views disagree",
            Sure::Measured,
            self.round,
            hole.at,
            say,
            fix,
        )
    }

    fn check(&self, out: &mut Vec<Finding>) {
        let axis = self.axis;
        let mut levels = self.round.levels(axis);
        levels.extend(self.threads());
        let found = gaps(&self.walls, &levels);
        let mut used = vec![false; found.len()];
        let holes: Vec<&Round> = self.round.holes().collect();
        let (shown, lost): (Vec<&Round>, Vec<&Round>) =
            holes.iter().copied().partition(|hole| self.shown(hole));
        let mut missing: Vec<&Round> = Vec::new();
        let mut done: Vec<(f64, f64)> = Vec::new();
        for hole in lost {
            let at = axis.of(hole.at);
            if done
                .iter()
                .any(|own| same(own.0, at) && same(own.1, hole.r))
            {
                continue;
            }
            done.push((at, hole.r));
            let wide = 2.0 * hole.r;
            let twin = |gap: &&(usize, &Gap)| {
                let other = holes
                    .iter()
                    .any(|own| same(axis.of(own.at), at) && same(2.0 * own.r, gap.1.wide()));
                same(gap.1.middle(), at) && !other
            };
            let sides: Vec<(usize, &Gap)> = found.iter().enumerate().collect();
            let inner = !self.round.rounds.iter().any(|own| {
                own.ink != Ink::Center && own.at.to(hole.at) < CLOSE && own.r < hole.r - CLOSE
            });
            let close = |gap: f64| gap > 0.5 * wide && gap < 2.0 * wide;
            let width = sides
                .iter()
                .filter(|_| inner || !self.flat.cut())
                .filter(twin)
                .filter(|gap| close(gap.1.wide()))
                .min_by(|a, b| {
                    (a.1.wide() - wide)
                        .abs()
                        .total_cmp(&(b.1.wide() - wide).abs())
                });
            let moved = sides
                .iter()
                .filter(|gap| same(gap.1.wide(), wide) && !gap.1.known)
                .min_by(|a, b| {
                    (a.1.middle() - at)
                        .abs()
                        .total_cmp(&(b.1.middle() - at).abs())
                });
            if let Some((index, gap)) = width {
                if let Some(slot) = used.get_mut(*index) {
                    *slot = true;
                }
                let say = format!(
                    "is {} wide in {} (lines at {} = {} and {})",
                    short(gap.wide()),
                    self.flat.name(),
                    axis.word(),
                    short(gap.low),
                    short(gap.high)
                );
                let fix = format!(
                    "decide which is right and draw both views {} or {} wide",
                    short(wide),
                    short(gap.wide())
                );
                out.push(self.told(hole, &say, fix));
            } else if let Some((index, gap)) = moved {
                if let Some(slot) = used.get_mut(*index) {
                    *slot = true;
                }
                let say = format!(
                    "sits at {} = {}, but at {} in {}",
                    axis.word(),
                    short(at),
                    short(gap.middle()),
                    self.flat.name()
                );
                let fix = format!(
                    "move it by {} in one view",
                    short((gap.middle() - at).abs())
                );
                out.push(self.told(hole, &say, fix));
            } else if !self.round.edged(hole) {
                missing.push(hole);
            }
        }
        self.missing(&shown, &missing, out);
        self.extra(&found, &used, out);
    }

    fn missing(&self, shown: &[&Round], missing: &[&Round], out: &mut Vec<Finding>) {
        let sees = self.flat.drawn(Ink::Hidden) && !self.flat.cut();
        if !sees || missing.is_empty() || missing.len() > 3 {
            return;
        }
        for hole in missing {
            let at = self.axis.of(hole.at);
            let say = format!(
                "has no lines in {} at {} = {} and {}",
                self.flat.name(),
                self.axis.word(),
                short(at - hole.r),
                short(at + hole.r)
            );
            let fix = format!(
                "add its hidden lines to {}, or say that it is only a mark on the face",
                self.flat.name()
            );
            let twin = shown.iter().any(|own| same(own.r, hole.r));
            let sole = !shown.iter().any(|own| same(self.axis.of(own.at), at));
            let sure = if twin || (sole && self.centred(at)) {
                Sure::Measured
            } else {
                Sure::Likely
            };
            out.push(Finding {
                sure,
                ..self.told(hole, &say, fix)
            });
        }
    }

    fn extra(&self, found: &[Gap], used: &[bool], out: &mut Vec<Finding>) {
        if self.flat.cut() || self.round.cut() {
            return;
        }
        let none = self.round.holes().next().is_none();
        let levels = self.round.levels(self.axis);
        let close = |level: f64| levels.iter().any(|own| (own - level).abs() < BLEND);
        for (gap, _) in found.iter().zip(used).filter(|(_, used)| !**used) {
            let bare = none && gap.ink != Ink::Hidden;
            let blent = close(gap.low) && close(gap.high);
            if gap.known || blent || bare || !self.centred(gap.middle()) {
                continue;
            }
            let sure = if self.round.drawn(Ink::Hidden) {
                Sure::Measured
            } else {
                Sure::Likely
            };
            let at = place(self.axis, gap.middle(), f64::midpoint(gap.from, gap.to));
            let say = format!(
                "{} mm wide at {} = {} here, with nothing there in {}",
                short(gap.wide()),
                self.axis.word(),
                short(gap.middle()),
                self.round.name()
            );
            let fix = format!("add it to {}, or take it out here", self.round.name());
            out.push(Finding::new(
                "views disagree",
                sure,
                self.flat,
                at,
                say,
                fix,
            ));
        }
    }
}

fn spans(a: &Look<'_>, b: &Look<'_>, out: &mut Vec<Finding>) {
    if (a.seen.scale / b.seen.scale - 1.0).abs() > 1e-6 || a.cut() || b.cut() {
        return;
    }
    let (one, two) = (a.seen.view.area, b.seen.view.area);
    for axis in Axis::BOTH {
        let across = axis.other();
        let clear =
            across.of(one.low) > across.of(two.high) || across.of(two.low) > across.of(one.high);
        let by = (axis.of(two.low) - axis.of(one.low)) * a.seen.scale;
        let end = (axis.of(two.high) - axis.of(one.high)) * a.seen.scale;
        let (wide, other) = (a.span(axis), b.span(axis));
        let flush = same(by, 0.0) || same(end, 0.0) || same(by, -end);
        let alike = (wide - other).abs() < 0.12 * wide.max(other);
        if !clear || !flush || !alike || (wide - other).abs() < 2.0 * CLOSE {
            continue;
        }
        let holes = a.seen.view.centers.len().min(b.seen.view.centers.len());
        if holes == 0 {
            continue;
        }
        let word = if axis == Axis::X { "wide" } else { "high" };
        let say = format!(
            "{} is {} {word}, but {} beside it is {}",
            a.name(),
            short(wide),
            b.name(),
            short(other)
        );
        let fix = "draw both views of one part the same size along the edge they share".to_owned();
        let at = P2::new(a.seen.wide() / 2.0, 0.0);
        out.push(Finding::new(
            "views disagree",
            Sure::Measured,
            a,
            at,
            say,
            fix,
        ));
    }
}

fn depth(looks: &[Look<'_>], out: &mut Vec<Finding>) {
    for front in looks {
        let top = looks
            .iter()
            .find(|own| own.name() != front.name() && shared(front, own, Axis::X).is_some());
        let side = looks
            .iter()
            .find(|own| own.name() != front.name() && shared(front, own, Axis::Y).is_some());
        let Some((top, side)) = top.zip(side) else {
            continue;
        };
        let (deep, wide) = (top.span(Axis::Y), side.span(Axis::X));
        let alike = (deep - wide).abs() < 0.3 * deep.max(wide);
        if top.cut() || side.cut() || front.cut() || same(deep, wide) || !alike {
            continue;
        }
        let say = format!(
            "the part is {} deep in {}, but {} in {}",
            short(deep),
            top.name(),
            short(wide),
            side.name()
        );
        let fix = format!("draw both {} or {} deep", short(deep), short(wide));
        out.push(Finding::new(
            "views disagree",
            Sure::Measured,
            top,
            P2::default(),
            say,
            fix,
        ));
        return;
    }
}

fn steps(round: &Look<'_>, flat: &Look<'_>, axis: Axis, out: &mut Vec<Finding>) {
    if round.cut() || flat.cut() || !round.drawn(Ink::Hidden) {
        return;
    }
    let levels = round.levels(axis);
    let bold = |wall: &&Wall| wall.ink == Ink::Outline;
    let walls = flat.walls(axis);
    let mut lost: Vec<&Wall> = walls
        .iter()
        .filter(bold)
        .filter(|wall| !near(wall.at, &levels))
        .collect();
    lost.dedup_by(|a, b| same(a.at, b.at));
    let [wall] = lost.as_slice() else { return };
    let at = place(axis, wall.at, f64::midpoint(wall.low, wall.high));
    if out
        .iter()
        .any(|own| own.kind == "views disagree" && own.view == flat.name())
    {
        return;
    }
    let say = format!(
        "the edge through {} has no line or corner at {} = {} in {}",
        spot(at),
        axis.word(),
        short(wall.at),
        round.name()
    );
    let fix = "draw the step at the same place in both views".to_owned();
    out.push(Finding::new(
        "views disagree",
        Sure::Likely,
        flat,
        at,
        say,
        fix,
    ));
}

pub(super) fn check(looks: &[Look<'_>], sizes: usize, out: &mut Vec<Finding>) {
    for (index, round) in looks.iter().enumerate() {
        for (other, flat) in looks.iter().enumerate() {
            if index == other {
                continue;
            }
            if index < other {
                spans(round, flat, out);
            }
            for axis in Axis::BOTH {
                if shared(round, flat, axis).is_none() {
                    continue;
                }
                let walls = flat.walls(axis);
                let walls = walls
                    .into_iter()
                    .filter(|wall| matches!(wall.ink, Ink::Outline | Ink::Hidden))
                    .collect();
                let sides = Sides {
                    round,
                    flat,
                    axis,
                    walls,
                };
                sides.check(out);
                steps(round, flat, axis, out);
            }
        }
    }
    if sizes > 0 {
        depth(looks, out);
    }
}

pub(super) fn any(looks: &[Look<'_>]) -> bool {
    let pairs = looks.iter().enumerate();
    pairs.clone().any(|(index, one)| {
        looks.iter().skip(index + 1).any(|two| {
            Axis::BOTH
                .into_iter()
                .any(|axis| shared(one, two, axis).is_some())
        })
    })
}
