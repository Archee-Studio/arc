mod fork;
mod shelf;

use std::f64::consts::FRAC_PI_2;

pub(crate) use crate::ink::flat::{Box2, Ink, P2, Path2, Stroke};
pub(crate) use crate::ink::merge::near;
pub(crate) use crate::ink::paper::{ARROW, Item, Lead, Sign, TEXT, Tag, wide};
pub(crate) use crate::layout::sheet::extent;
use crate::layout::marks::Frame;
pub(crate) use crate::layout::rules::steer::Side;
use crate::layout::signs::draw::{CELL, Drawn, centre, datum, finish, gauge};
use crate::layout::signs::joint::{Heading, weld};
use crate::layout::signs::place::{cross, limits, target};
use crate::layout::signs::read::{Look, Mark};
use crate::layout::signs::space::Space;
use crate::layout::signs::stack;

use crate::layout::signs::seat::fork::fork_options;
use crate::layout::signs::seat::shelf::{beside, framed, near_by, noted, shelves};

const OVER_Y_WEIGHT: f64 = 0.5;
const SIDE_MISS_PENALTY: f64 = 120.0;
const SIDE_OFF_AXIS_PENALTY: f64 = 40.0;

fn side_bias(sign: &Sign, side: Side) -> f64 {
    let body = Sign {
        leads: Vec::new(),
        ..sign.clone()
    };
    let Some(area) = extent(&body.placed()) else {
        return 0.0;
    };
    let mid = area.low.mix(area.high, 0.5);
    let tips: Vec<P2> = sign
        .leads
        .iter()
        .filter_map(|lead| lead.points.first().copied())
        .collect();
    let tip = if tips.is_empty() {
        sign.at
    } else {
        let sum = tips
            .iter()
            .fold(P2::default(), |acc, p| acc.shift(p.x, p.y));
        let n = f64::from(u32::try_from(tips.len()).unwrap_or(1));
        P2::new(sum.x / n, sum.y / n)
    };
    let delta = P2::new(mid.x - tip.x, mid.y - tip.y);
    let way = side.way();
    let along = delta.dot(way);
    if along <= 0.0 {
        SIDE_MISS_PENALTY
    } else if along < delta.dot(way.left()).abs() {
        SIDE_OFF_AXIS_PENALTY
    } else {
        0.0
    }
}

struct Seat<'s> {
    frame: &'s Frame,
    strokes: &'s [Stroke],
    items: &'s [Item],
    space: &'s Space,
    body: Box2,
}

#[derive(Clone, Copy)]
struct Foot {
    at: P2,
    way: Option<P2>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FootMode {
    Feature,
    Tag,
}

impl Seat<'_> {
    fn flat(&self, way: arc_kernel::solid::V3) -> P2 {
        let zero = self.frame.flat(arc_kernel::solid::V3::default());
        zero.way(self.frame.flat(way))
    }

    fn tilt(&self, way: arc_kernel::solid::V3) -> Option<P2> {
        let zero = self.frame.flat(arc_kernel::solid::V3::default());
        let seen = self.frame.flat(way);
        (zero.to(seen) > 0.5 * self.frame.scale).then(|| zero.way(seen))
    }

    fn drawn(&self, p: P2) -> bool {
        self.strokes
            .iter()
            .any(|stroke| stroke.ink == Ink::Outline && near(&stroke.path, p))
    }

    fn feet_of(&self, site: &crate::layout::signs::site::Site, mode: FootMode) -> Vec<Foot> {
        let spots = site.spots(&self.frame.camera);
        let feet = spots.into_iter().map(|spot| Foot {
            at: self.frame.flat(spot.at),
            way: spot.normal.map(|normal| self.flat(normal)),
        });
        feet.filter(|foot| foot.way.is_none() || mode == FootMode::Tag || self.drawn(foot.at))
            .collect()
    }

    fn feet(&self, mark: &Mark) -> Vec<Foot> {
        let mode = if matches!(mark.look, Look::Tag(_)) {
            FootMode::Tag
        } else {
            FootMode::Feature
        };
        self.feet_of(&mark.site, mode)
    }

    fn lines(&self, feet: &[Foot]) -> Vec<Foot> {
        let mut out = Vec::new();
        for item in self.items {
            let Item::Dim(dim) = item else { continue };
            let held = |p: P2| {
                let off = |foot: &Foot, to: P2| P2::new(to.x - foot.at.x, to.y - foot.at.y);
                let side = |foot: &&Foot| {
                    let way = foot.way.unwrap_or_default();
                    off(foot, p).dot(way).abs() < 0.02 && dim.a.way(dim.b).dot(way).abs() > 0.999
                };
                let Some(first) = feet.iter().find(side) else {
                    return false;
                };
                let along = first.way.unwrap_or_default().left();
                let spots = feet
                    .iter()
                    .filter(side)
                    .map(|foot| off(first, foot.at).dot(along));
                let low = spots.clone().fold(0.0, f64::min);
                let high = spots.fold(0.0, f64::max);
                let slack = 0.08 * (high - low);
                (low - slack..=high + slack).contains(&off(first, p).dot(along))
            };
            if held(dim.a) && held(dim.b) && dim.label.contains('\u{2300}') {
                let (a, b) = dim.ends();
                let tight = dim.words().at.to(b) < dim.words().at.to(a);
                let far = dim.a.to(dim.b) < wide(&dim.label, TEXT) + 1.0;
                out.push(Foot {
                    at: a,
                    way: Some(b.way(a)),
                });
                if !(tight && far) {
                    out.push(Foot {
                        at: b,
                        way: Some(a.way(b)),
                    });
                }
            }
        }
        out
    }

    fn placed(&self, sign: &Sign, skip: f64) -> Option<f64> {
        let body = Sign {
            leads: Vec::new(),
            ..sign.clone()
        };
        let mut low = extent(&body.placed())?;
        let mut crossing = 0.0;
        if sign.name == "ARC_CENTRE" {
            let words = |item: &Item| matches!(item, Item::Words(_));
            let placed: Vec<Item> = body.placed().into_iter().filter(words).collect();
            low = extent(&placed)?;
            let end = P2::new(low.low.x - 1.0, low.low.y - 1.0);
            let tip = if (end.x - sign.at.x).abs() < low.high.x + 1.0 - sign.at.x {
                end
            } else {
                P2::new(low.high.x + 1.0, end.y)
            };
            crossing = self.space.crossed(&[sign.at, tip], skip)?;
        } else if sign.leads.is_empty() {
            let up = P2::new(-sign.turn.sin(), sign.turn.cos());
            low = extent(
                &body
                    .placed()
                    .iter()
                    .map(|item| match item {
                        Item::Stroke(stroke) => Item::Stroke(Stroke {
                            ink: stroke.ink,
                            path: trimmed(&stroke.path, sign.at, up),
                        }),
                        other => other.clone(),
                    })
                    .filter(|item| !matches!(item, Item::Fill(_)))
                    .collect::<Vec<_>>(),
            )?;
        }
        let room = self.space.room(low, 1.0)? * 3.0;
        let middle = low.low.mix(low.high, 0.5);
        let inside = if self.body.holds(middle) { 12.0 } else { 0.0 };
        let over = overhang(low, self.body) * OVER_Y_WEIGHT;
        sign.leads
            .iter()
            .map(|lead| self.space.crossed(&lead.points, skip))
            .try_fold(room + inside + over + crossing, |sum, one| Some(sum + one?))
    }
}

fn overhang(area: Box2, body: Box2) -> f64 {
    (area.high.y - body.high.y).max(0.0) + (body.low.y - area.low.y).max(0.0)
}

fn trimmed(path: &Path2, at: P2, up: P2) -> Path2 {
    let lift = |p: P2| {
        let high = P2::new(p.x - at.x, p.y - at.y).dot(up);
        p.along(up, (1.6 - high).max(0.0))
    };
    match path {
        Path2::Line(a, b) => Path2::Line(lift(*a), lift(*b)),
        other => other.clone(),
    }
}

fn led(name: &'static str, drawn: &Drawn, at: P2, lead: Lead) -> Sign {
    let shift = |tag: &Tag| tag.clone();
    Sign {
        name,
        at,
        turn: 0.0,
        parts: drawn.parts.clone(),
        tags: drawn.tags.iter().map(shift).collect(),
        leads: vec![lead],
        code: drawn.code.clone(),
        grid: None,
        layer: None,
    }
}

fn options(seat: &Seat<'_>, mark: &Mark) -> Vec<(Sign, f64)> {
    if !mark.also.is_empty() && matches!(mark.look, Look::Finish { .. }) {
        return fork_options(seat, mark);
    }
    let feet = seat.feet(mark);
    let lines = if mark.axis {
        seat.lines(&feet)
    } else {
        Vec::new()
    };
    let feet = if lines.is_empty() { feet } else { lines };
    let mut out = Vec::new();
    for (index, foot) in feet.iter().enumerate() {
        let late = f64::from(u32::try_from(index).unwrap_or(0)) * 1.5;
        match &mark.look {
            Look::Datum(letter) => {
                let Some(way) = foot.way else { continue };
                for stem in [2.0, 6.0, 12.0, 20.0, 30.0, 42.0, 56.0] {
                    out.push((datum(letter, foot.at, way, stem), stem + late));
                }
            }
            Look::Gauge { .. } => {
                let Some(drawn) = gauge(&mark.look) else {
                    continue;
                };
                out.extend(framed(foot, seat.body, &drawn, CELL, late));
            }
            Look::Finish { .. } => {
                let turn = foot.way.and_then(|way| {
                    let steep = way.x < -0.9;
                    (way.y > 0.9 || steep).then_some(if steep { FRAC_PI_2 } else { 0.0 })
                });
                if let Some((sign, _)) = turn.and_then(|turn| finish(&mark.look, foot.at, turn)) {
                    out.push((sign, late));
                }
                let build = |end: P2, points: Vec<P2>, back: bool, dot: bool| {
                    let long = finish(&mark.look, end, 0.0).map_or(0.0, |(_, long)| long);
                    let way = if back { -1.0 } else { 1.0 };
                    let foot = end.shift(if back { -long } else { 4.0 }, 0.0);
                    let mut points = points;
                    if let Some(last) = points.last_mut() {
                        *last = end.shift(way * if back { long + 3.0 } else { 7.0 }, 0.0);
                    }
                    let mut sign = finish(&mark.look, foot, 0.0)
                        .map_or_else(|| datum("", foot, P2::new(0.0, 1.0), 0.0), |(sign, _)| sign);
                    sign.leads = vec![Lead {
                        points,
                        dot,
                        arrow: ARROW,
                    }];
                    sign
                };
                let last = shelves(foot, seat.body, &build).into_iter();
                out.extend(last.map(|(s, c)| (s, c + late + 6.0)));
            }
            Look::Weld(joint) => {
                let build = |end: P2, points: Vec<P2>, back: bool, dot: bool| {
                    let drawn = weld(joint, if back { Heading::Left } else { Heading::Right });
                    let low = end.shift(if back { -drawn.width } else { 0.0 }, 0.0);
                    led(
                        "ARC_WELD",
                        &drawn,
                        low,
                        Lead {
                            points,
                            dot,
                            arrow: ARROW,
                        },
                    )
                };
                out.extend(
                    shelves(foot, seat.body, &build)
                        .into_iter()
                        .map(|(s, c)| (s, c + late)),
                );
            }
            Look::Lean(lean) => {
                let Some(way) = seat.tilt(lean.fall) else {
                    continue;
                };
                out.extend(beside(foot, seat.body, "ARC_LEAN", &lean.drawn(way), late));
            }
            Look::Edge(values) => {
                let drawn = limits(values);
                let build = |end: P2, mut points: Vec<P2>, _: bool, dot: bool| {
                    if points.len() > 2 {
                        points.pop();
                    }
                    let low = points.last().copied().unwrap_or(end);
                    let lead = Lead {
                        points,
                        dot,
                        arrow: ARROW,
                    };
                    led("ARC_EDGE", &drawn, low, lead)
                };
                let all = shelves(foot, seat.body, &build).into_iter();
                out.extend(all.map(|(sign, cost)| (sign, cost + late)));
            }
            Look::Target { name, size } => {
                if foot.way.is_none() {
                    out.extend(beside(
                        foot,
                        seat.body,
                        "ARC_TARGET",
                        &target(name, size),
                        late,
                    ));
                }
            }
            Look::Text(text) => {
                out.extend(beside(foot, seat.body, "ARC_NOTE", &noted(text), late));
            }
            Look::Tag(text) => {
                out.extend(near_by(foot, text).map(|sign| (sign, late)));
                out.extend(beside(
                    foot,
                    seat.body,
                    "ARC_NOTE",
                    &noted(text),
                    late + 8.0,
                ));
            }
            Look::Centre { .. } => {}
        }
    }
    if let (Look::Centre { text, keep }, Some(core)) = (&mark.look, mark.site.core()) {
        out.extend(middles(seat, text, *keep, core));
    }
    out
}

fn middles(
    seat: &Seat<'_>,
    text: &str,
    keep: Option<bool>,
    core: crate::layout::signs::site::Spot,
) -> Vec<(Sign, f64)> {
    let at = seat.frame.flat(core.at);
    let Some(way) = core.normal.map(|normal| seat.flat(normal)) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for drop in [10.0, 16.0, 24.0, 34.0, 46.0] {
        for up in [-1.0, 1.0] {
            let side = if way.x < -0.5 { -1.0 } else { 1.0 };
            let knee = P2::new(side * (4.0 + drop * 0.5), up * drop);
            let (mut sign, _) = centre(text, keep, way, knee);
            sign.at = at;
            out.push((sign, drop));
        }
    }
    out
}

fn held(strokes: &[Stroke]) -> Box2 {
    crate::ink::flat::bounds(strokes).unwrap_or(Box2 {
        low: P2::default(),
        high: P2::default(),
    })
}

pub(crate) fn shown(frame: &Frame, strokes: &[Stroke], mark: &Mark) -> u8 {
    let body = held(strokes);
    let seat = Seat {
        frame,
        strokes,
        items: &[],
        space: &Space::default(),
        body,
    };
    if let (Look::Centre { .. }, Some(core)) = (&mark.look, mark.site.core()) {
        let along = core
            .normal
            .map_or(1.0, |n| n.dot(frame.camera.toward).abs());
        return if along < 1e-6 { 3 } else { 0 };
    }
    if !mark.also.is_empty() {
        let primary = seat.feet_of(&mark.site, FootMode::Feature);
        let all_seen = !primary.is_empty()
            && mark
                .also
                .iter()
                .all(|site| !seat.feet_of(site, FootMode::Feature).is_empty());
        return if all_seen { 4 } else { 0 };
    }
    let feet = seat.feet(mark);
    match &mark.look {
        Look::Lean(lean) if seat.tilt(lean.fall).is_none() => return 0,
        Look::Tag(_) => {
            let round = |pose: &arc_kernel::solid::Pose| pose.x.dot(frame.camera.toward).abs() > 1.0 - 1e-6;
            let seen =
                matches!(&mark.site, crate::layout::signs::site::Site::Ring { pose, .. } if round(pose));
            return if seen { 3 } else { 0 };
        }
        Look::Target { .. } => {
            return if feet.iter().any(|foot| foot.way.is_none()) {
                3
            } else {
                0
            };
        }
        _ => {}
    }
    if feet.iter().any(|foot| foot.way.is_some()) {
        3
    } else {
        u8::from(!feet.is_empty() && !matches!(mark.look, Look::Datum(_)))
    }
}

fn gauge_options(seat: &Seat<'_>, mark: &Mark, drawn: &Drawn, height: f64) -> Vec<(Sign, f64)> {
    let feet = seat.feet(mark);
    let lines = if mark.axis {
        seat.lines(&feet)
    } else {
        Vec::new()
    };
    let feet = if lines.is_empty() { feet } else { lines };
    let mut out = Vec::new();
    for (index, foot) in feet.iter().enumerate() {
        let late = f64::from(u32::try_from(index).unwrap_or(0)) * 1.5;
        out.extend(framed(foot, seat.body, drawn, height, late));
    }
    out
}

pub(crate) fn seat(
    frame: &Frame,
    strokes: &[Stroke],
    items: &mut Vec<Item>,
    marks: &[&Mark],
) -> Vec<String> {
    let mut lost = Vec::new();
    let body = held(strokes);
    let mut space = Space::new(items);
    let order = |mark: &&Mark| match mark.look {
        Look::Datum(_) => 0,
        Look::Finish { .. } => 1,
        _ => 2,
    };
    let mut sorted: Vec<&Mark> = marks.to_vec();
    sorted.sort_by_key(order);
    let pick = |seat: &Seat<'_>, candidates: Vec<(Sign, f64)>, side: Option<Side>| {
        candidates
            .into_iter()
            .filter_map(|(sign, cost)| {
                let bias = side.map_or(0.0, |side| side_bias(&sign, side));
                Some((seat.placed(&sign, 1.0)? * 2.0 + cost + bias, sign))
            })
            .reduce(|a, b| if b.0 < a.0 { b } else { a })
    };
    for entry in stack::group(&sorted) {
        let seat = Seat {
            frame,
            strokes,
            items,
            space: &space,
            body,
        };
        let (name, is_target, layer, best) = match entry {
            stack::Entry::Single(mark) => {
                let target = matches!(mark.look, Look::Target { .. });
                let best = pick(&seat, options(&seat, mark), mark.steer.side);
                (
                    mark.name.as_str(),
                    target,
                    mark.steer.layer.as_deref(),
                    best,
                )
            }
            stack::Entry::Stack(group) => {
                let Some(first) = group.first().copied() else {
                    continue;
                };
                let best = stack::draw(&group).and_then(|(drawn, h)| {
                    pick(
                        &seat,
                        gauge_options(&seat, first, &drawn, h),
                        first.steer.side,
                    )
                });
                (
                    first.name.as_str(),
                    false,
                    first.steer.layer.as_deref(),
                    best,
                )
            }
        };
        match best {
            Some((_, mut sign)) => {
                if let Some(layer) = layer {
                    sign.layer = Some(layer.to_owned());
                }
                let tip = sign.leads.first().and_then(|lead| lead.points.first());
                let spot = match (is_target, tip) {
                    (true, Some(tip)) => cross(*tip).to_vec(),
                    _ => Vec::new(),
                };
                for item in spot.into_iter().chain([Item::Sign(Box::new(sign))]) {
                    space.add(&item);
                    items.push(item);
                }
            }
            None => lost.push(format!(
                "there is no room for the mark on {name}; use a larger scale or another view",
            )),
        }
    }
    lost
}
