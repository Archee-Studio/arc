pub(crate) use crate::ink::flat::{Box2, P2};
pub(crate) use crate::ink::paper::{ARROW, Anchor, Lead, Sign, TEXT, Tag, wide};
use crate::layout::signs::draw::{Drawn, line, words};
use crate::layout::signs::seat::{Foot, led};

pub(crate) const REACH: [f64; 10] = [8.0, 12.0, 13.5, 17.0, 23.0, 30.0, 38.0, 47.0, 57.0, 68.0];
const SIDE_REACH: [f64; 3] = [4.0, 8.0, 12.0];
const SIDE_RUN: [f64; 3] = [16.0, 26.0, 38.0];
const SIDE_WEIGHT: f64 = 0.5;
const SIDE_BUMP: f64 = 0.2;
const INNER_SIDE_BUMP: f64 = 1.0;
const TURN_BACK_BUMP: f64 = 1.5;
const EDGE_TOL: f64 = 1.0;
pub(crate) const SHELF: f64 = 4.0;
pub(crate) const SHORT_SHELF: f64 = 2.0;

pub(crate) type Build<'b> = &'b dyn Fn(P2, Vec<P2>, bool, bool) -> Sign;

pub(crate) fn shelves(foot: &Foot, body: Box2, build: Build<'_>) -> Vec<(Sign, f64)> {
    let mut out = Vec::new();
    let at = foot.at;
    for reach in REACH {
        let Some(way) = foot.way else {
            for (x, y) in [(1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)] {
                let knee = at.shift(x * reach * 0.8, y * reach * 0.8);
                let end = knee.shift(x * SHELF, 0.0);
                out.push((build(end, vec![at, knee, end], x < 0.0, true), reach));
            }
            continue;
        };
        if way.y.abs() < 0.2 {
            let end = at.along(way, reach);
            out.push((build(end, vec![at, end], way.x < 0.0, false), reach - 4.0));
            for up in [1.0, -1.0] {
                for rise in [8.0, 14.0, 22.0] {
                    let knee = at.along(way, reach * 0.7);
                    let end = knee.shift(0.0, up * rise);
                    for (side, bump) in [(way.x.signum(), 0.0), (-way.x.signum(), TURN_BACK_BUMP)] {
                        let last = end.shift(side * SHELF, 0.0);
                        let points = vec![at, knee, end, last];
                        out.push((build(last, points, side < 0.0, false), reach + rise + bump));
                    }
                }
            }
            continue;
        }
        let knee = at.along(way, reach);
        for (shelf, bump) in [(SHELF, 0.0), (SHORT_SHELF, 0.1)] {
            for side in [1.0, -1.0] {
                let end = knee.shift(side * shelf, 0.0);
                out.push((
                    build(end, vec![at, knee, end], side < 0.0, false),
                    reach + bump,
                ));
            }
        }
    }
    if let Some(way) = foot.way.filter(|way| way.y.abs() >= 0.2) {
        let extra = if at_vertical_edge(at, way, body) {
            SIDE_BUMP
        } else {
            INNER_SIDE_BUMP
        };
        for reach in SIDE_REACH {
            let knee = at.along(way, reach);
            for run in SIDE_RUN {
                for side in [1.0, -1.0] {
                    let end = knee.shift(side * run, 0.0);
                    let cost = run.mul_add(SIDE_WEIGHT, reach + extra);
                    out.push((build(end, vec![at, knee, end], side < 0.0, false), cost));
                }
            }
        }
    }
    out
}

fn at_vertical_edge(at: P2, way: P2, body: Box2) -> bool {
    (way.y > 0.2 && at.y >= body.high.y - EDGE_TOL)
        || (way.y < -0.2 && at.y <= body.low.y + EDGE_TOL)
}

pub(crate) fn noted(text: &str) -> Drawn {
    let width = wide(text, TEXT);
    Drawn {
        parts: vec![line((0.0, 0.0), (width, 0.0))],
        tags: vec![Tag {
            name: "TEXT",
            words: words(P2::new(0.0, 1.0), text, Anchor::Left),
        }],
        width,
        code: None,
    }
}

pub(crate) fn near_by(foot: &Foot, text: &str) -> Option<Sign> {
    let way = foot.way?;
    let (half, high) = (wide(text, TEXT) / 2.0, TEXT / 2.0);
    let reach = way.x.abs().mul_add(half, way.y.abs() * high) + 1.6;
    let middle = foot.at.along(way, reach);
    Some(Sign {
        name: "ARC_HOLE",
        at: middle,
        turn: 0.0,
        parts: Vec::new(),
        tags: vec![Tag {
            name: "HOLE",
            words: words(P2::new(0.0, -high), text, Anchor::Middle),
        }],
        leads: Vec::new(),
        code: None,
        grid: None,
        layer: None,
    })
}

pub(crate) fn beside(
    foot: &Foot,
    body: Box2,
    name: &'static str,
    drawn: &Drawn,
    late: f64,
) -> Vec<(Sign, f64)> {
    let build = |end: P2, points: Vec<P2>, back: bool, dot: bool| {
        let low = end.shift(if back { -drawn.width } else { 0.0 }, 0.0);
        let lead = Lead {
            points,
            dot,
            arrow: ARROW,
        };
        led(name, drawn, low, lead)
    };
    let all = shelves(foot, body, &build).into_iter();
    all.map(|(sign, cost)| (sign, cost + late)).collect()
}

pub(crate) fn framed(
    foot: &Foot,
    body: Box2,
    drawn: &Drawn,
    height: f64,
    late: f64,
) -> Vec<(Sign, f64)> {
    let build = |end: P2, points: Vec<P2>, back: bool, dot: bool| {
        let left = if back { drawn.width } else { 0.0 };
        let low = end.shift(-left, -height / 2.0);
        let lead = Lead {
            points,
            dot,
            arrow: ARROW,
        };
        led("ARC_FRAME", drawn, low, lead)
    };
    let all = shelves(foot, body, &build).into_iter();
    all.map(|(sign, cost)| (sign, cost + late)).collect()
}
