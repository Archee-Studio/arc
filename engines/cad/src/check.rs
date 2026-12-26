mod bijection;
mod hatch_proof;
mod layout;
mod m6;
mod views_proof;
mod watermark;

pub use bijection::{BijectionReport, prove_bijection};
pub use hatch_proof::{HatchConflict, HatchProofReport, prove_hatch_alternation};
pub use m6::{M6Hit, M6Report, audit_m6};
pub use views_proof::{
    ViewBox, ViewClip, ViewMisalignment, ViewsProofReport, prove_view_bounds, prove_views,
};
pub use watermark::{
    WATERMARK_PREFIX, WatermarkStatus, sha256_hex, stamp_dxf_comment, stamp_watermark,
    verify_watermark,
};

use arc_design::{Quantity, Value};
use serde::Serialize;

use crate::clash::Plate;
use crate::flat::{Ink, P2, Path2};
use crate::paper::{Item, Sheet};

const NEAR: f64 = 0.01;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Told {
    pub kind: &'static str,
    pub name: String,
    pub facts: Vec<(&'static str, Value)>,
}

impl Told {
    pub(crate) fn fault(name: &str, say: String) -> Self {
        Self {
            kind: "fault",
            name: name.to_owned(),
            facts: vec![("say", Value::Text(say)), ("count", number(1.0))],
        }
    }

    #[must_use]
    pub fn say(&self) -> Option<&str> {
        let found = self.facts.iter().find(|(name, _)| *name == "say")?;
        found.1.text()
    }
}

pub(crate) const fn number(value: f64) -> Value {
    Value::Number(Quantity::plain(value))
}

type Line = (P2, P2);

pub(crate) fn crossing(one: &Line, two: &Line) -> Option<P2> {
    let (p, q) = (
        P2::new(one.1.x - one.0.x, one.1.y - one.0.y),
        P2::new(two.1.x - two.0.x, two.1.y - two.0.y),
    );
    let det = p.x.mul_add(q.y, -(p.y * q.x));
    if det.abs() < 1e-6 {
        return None;
    }
    let by = P2::new(two.0.x - one.0.x, two.0.y - one.0.y);
    let s = by.x.mul_add(q.y, -(by.y * q.x)) / det;
    let t = by.x.mul_add(p.y, -(by.y * p.x)) / det;
    let inside = |s: f64, line: &Line| {
        let edge = 0.2 / line.0.to(line.1).max(0.5);
        s > edge && s < 1.0 - edge
    };
    (inside(s, one) && inside(t, two)).then(|| one.0.mix(one.1, s))
}

fn off(tip: P2, path: &Path2) -> f64 {
    match path {
        Path2::Arc {
            center,
            radius,
            from,
            sweep,
        } => {
            let start = if *sweep < 0.0 { from + sweep } else { *from };
            let turn = (tip.y - center.y).atan2(tip.x - center.x);
            let past = (turn - start + 1e-3).rem_euclid(std::f64::consts::TAU);
            if past <= sweep.abs() + 2e-3 {
                (tip.to(*center) - radius).abs()
            } else {
                f64::MAX
            }
        }
        Path2::Line(a, b) => {
            let way = a.way(*b);
            let by = P2::new(tip.x - a.x, tip.y - a.y).dot(way);
            a.along(way, by.clamp(0.0, a.to(*b))).to(tip)
        }
        _ => {
            let at = |step: u32| path.at(f64::from(step) / 256.0);
            let gaps = (0..256).map(|step| off(tip, &Path2::Line(at(step), at(step + 1))));
            gaps.fold(f64::MAX, f64::min)
        }
    }
}

fn round(sheet: &Sheet, out: &mut Vec<Told>) {
    let drawn = || {
        sheet.items.iter().filter_map(|item| match item {
            Item::Stroke(stroke) if stroke.ink != Ink::Dim => Some(&stroke.path),
            _ => None,
        })
    };
    for item in &sheet.items {
        let Item::Radius(radius) = item else { continue };
        let gap = drawn().map(|path| off(radius.tip, path));
        let gap = gap.fold(f64::MAX, f64::min);
        if gap > NEAR {
            out.push(Told::fault(
                &radius.label,
                format!("the arrow of \"{}\" does not touch its curve", radius.label),
            ));
        }
        let way = radius.center.way(radius.tip);
        let away = radius.path.first().map_or(0.0, |knee| {
            P2::new(knee.x - radius.tip.x, knee.y - radius.tip.y)
                .dot(way.left())
                .abs()
        });
        if away > NEAR {
            out.push(Told::fault(
                &radius.label,
                format!(
                    "the line of \"{}\" does not point at the centre; drop its `shift` along",
                    radius.label
                ),
            ));
        }
    }
}

fn pointers(sheet: &Sheet) -> Vec<(String, P2, Vec<Line>)> {
    let pairs = |points: &[P2]| {
        let pairs = points.windows(2).filter_map(|pair| match *pair {
            [a, b] => Some((a, b)),
            _ => None,
        });
        pairs.collect::<Vec<Line>>()
    };
    let mut out = Vec::new();
    for item in &sheet.items {
        match item {
            Item::Radius(radius) => {
                let mut path = vec![radius.tip];
                path.extend(&radius.path);
                out.push((radius.label.clone(), radius.center, pairs(&path)));
            }
            Item::Lead(lead) => {
                let Some(tip) = lead.points.first() else {
                    continue;
                };
                out.push((String::new(), *tip, pairs(&lead.points)));
            }
            _ => {}
        }
    }
    out
}

fn crosses(sheet: &Sheet, out: &mut Vec<Told>) {
    let all = pointers(sheet);
    for (index, (name, hub, lines)) in all.iter().enumerate() {
        for (other, seat, rest) in all.iter().skip(index + 1) {
            if hub.to(*seat) < NEAR {
                continue;
            }
            let met = lines
                .iter()
                .flat_map(|one| rest.iter().filter_map(|two| crossing(one, two)));
            if let Some(at) = met.into_iter().next() {
                let named = |name: &str| {
                    if name.is_empty() {
                        "an item".to_owned()
                    } else {
                        format!("\"{name}\"")
                    }
                };
                out.push(Told::fault(
                    if name.is_empty() { other } else { name },
                    format!(
                        "the leaders of {} and {} cross near {:.0}, {:.0} mm on the sheet; give one another `toward`",
                        named(name),
                        named(other),
                        at.x,
                        at.y
                    ),
                ));
            }
        }
    }
}

fn rows(sheet: &Sheet, out: &mut Vec<Told>) {
    let dims: Vec<(&str, P2, P2)> = sheet
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Dim(dim) => {
                let (a, b) = dim.ends();
                Some((dim.label.as_str(), a, b))
            }
            _ => None,
        })
        .collect();
    let least = 2.0f64.mul_add(sheet.text, -NEAR);
    for (index, (name, a, b)) in dims.iter().enumerate() {
        let way = a.way(*b);
        for (other, c, d) in dims.iter().skip(index + 1) {
            if way.dot(c.way(*d)).abs() < 1.0 - 1e-6 {
                continue;
            }
            let local = |p: &P2| P2::new(p.x - a.x, p.y - a.y);
            let gap = local(c).dot(way.left()).abs();
            let (s, t) = (local(c).dot(way), local(d).dot(way));
            let shared = s.max(t).min(a.to(*b)) - s.min(t).max(0.0);
            if gap < least && shared > 0.2 {
                out.push(Told::fault(
                    name,
                    format!(
                        "the rows of \"{name}\" and \"{other}\" are {gap:.1} mm apart; keep {:.0} mm",
                        2.0 * sheet.text
                    ),
                ));
            }
        }
    }
}

pub(crate) fn faults(sheet: &Sheet) -> Vec<Told> {
    let mut out = Vec::new();
    round(sheet, &mut out);
    crosses(sheet, &mut out);
    rows(sheet, &mut out);
    let items = layout::item_plates(&sheet.items);
    let frame_plates: Vec<Plate> = layout::item_plates(&sheet.frame)
        .into_iter()
        .map(|(_, plate)| plate)
        .collect();
    layout::text_overlaps(&items, &frame_plates, &mut out);
    layout::frame_overflow(sheet, &items, &mut out);
    layout::balloon_overlaps(sheet, &items, &mut out);
    out
}

#[cfg(test)]
#[path = "check.test.rs"]
mod tests;

#[cfg(test)]
#[path = "check/fv.test.rs"]
mod fv_tests;
