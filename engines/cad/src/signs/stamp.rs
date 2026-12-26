use std::f64::consts::FRAC_PI_2;

use arc_design::Value;

use super::draw::{CELL, Drawn, datum, finish, gauge};
use super::joint::{Heading, weld};
use super::lean::{Kind, Lean};
use super::place::{limits, spread, target};
use super::read::{Look, look, shown};
use crate::flat::P2;
use crate::paper::{ARROW, Lead, Sign};
use crate::steer::Steer;

const SHELF: f64 = 4.0;

#[derive(Clone, Copy, Debug)]
pub struct Stand {
    pub tip: P2,
    pub end: P2,
    pub normal: Option<P2>,
    pub lean: Option<(f64, P2)>,
}

fn known(value: &Value, stand: &Stand) -> Result<Look, String> {
    for kind in Kind::ALL {
        let word = kind.word();
        let Some(given) = value.field(word) else {
            continue;
        };
        let (rate, _) = stand
            .lean
            .ok_or_else(|| format!("a {word} is read from a line that leans"))?;
        return Lean::settled(rate, given, kind).map(Look::Lean);
    }
    if let Some(given) = value.field("edge") {
        return spread(given).map(Look::Edge);
    }
    if let Some(given) = value.field("target") {
        let size = value.field("size").map(shown).unwrap_or_default();
        return Ok(Look::Target {
            name: shown(given),
            size,
        });
    }
    look(value)
}

fn shelved(stand: &Stand, name: &'static str, drawn: &Drawn, drop: f64) -> Sign {
    let back = stand.end.x < stand.tip.x;
    let last = stand.end.shift(if back { -SHELF } else { SHELF }, 0.0);
    Sign {
        name,
        at: last.shift(if back { -drawn.width } else { 0.0 }, -drop),
        turn: 0.0,
        parts: drawn.parts.clone(),
        tags: drawn.tags.clone(),
        leads: vec![Lead {
            points: vec![stand.tip, stand.end, last],
            dot: false,
            arrow: ARROW,
        }],
        code: drawn.code.clone(),
        grid: None,
        layer: None,
    }
}

fn smooth(look: &Look, stand: &Stand) -> Option<Sign> {
    let on = stand.normal.and_then(|way| {
        let left = way.x < -0.99;
        (way.y > 0.99 || left).then_some(if left { FRAC_PI_2 } else { 0.0 })
    });
    if let Some(turn) = on {
        return finish(look, stand.tip, turn).map(|(sign, _)| sign);
    }
    let (_, long) = finish(look, stand.end, 0.0)?;
    let back = stand.end.x < stand.tip.x;
    let foot = stand.end.shift(if back { -long } else { 4.0 }, 0.0);
    let last = stand.end.shift(if back { -long - 3.0 } else { 7.0 }, 0.0);
    let (mut sign, _) = finish(look, foot, 0.0)?;
    sign.leads = vec![Lead {
        points: vec![stand.tip, stand.end, last],
        dot: false,
        arrow: ARROW,
    }];
    Some(sign)
}

pub fn stamp(value: &Value, stand: &Stand) -> Result<Sign, String> {
    let look = known(value, stand)?;
    let layer = Steer::read(value)?.layer;
    let nothing = || "this mark cannot be drawn here".to_owned();
    let mut sign = match &look {
        Look::Datum(letter) => {
            let away = stand.tip.way(stand.end);
            let way = stand.normal.unwrap_or(away);
            let stem = (stand.tip.to(stand.end) - 3.0).max(2.0);
            datum(letter, stand.tip, way, stem)
        }
        Look::Gauge { .. } => {
            let drawn = gauge(&look).ok_or_else(nothing)?;
            shelved(stand, "ARC_FRAME", &drawn, CELL / 2.0)
        }
        Look::Finish { .. } => smooth(&look, stand).ok_or_else(nothing)?,
        Look::Weld(joint) => {
            let back = stand.end.x < stand.tip.x;
            let drawn = weld(joint, if back { Heading::Left } else { Heading::Right });
            shelved(stand, "ARC_WELD", &drawn, 0.0)
        }
        Look::Lean(lean) => {
            let way = stand.lean.map_or_else(P2::default, |(_, way)| way);
            shelved(stand, "ARC_LEAN", &lean.drawn(way), 0.0)
        }
        Look::Edge(values) => {
            let mut sign = shelved(stand, "ARC_EDGE", &limits(values), 0.0);
            sign.at = stand.end;
            for lead in &mut sign.leads {
                lead.points.truncate(2);
            }
            sign
        }
        Look::Target { name, size } => {
            let mut sign = shelved(stand, "ARC_TARGET", &target(name, size), 0.0);
            for lead in &mut sign.leads {
                lead.arrow = 0.0;
            }
            sign
        }
        Look::Centre { .. } | Look::Tag(_) | Look::Text(_) => {
            return Err(
                "`add mark` draws taper, slope, edge, target, datum, tolerance, ra, rz or weld"
                    .to_owned(),
            );
        }
    };
    sign.layer = layer;
    Ok(sign)
}
