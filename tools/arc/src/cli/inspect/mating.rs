use arc_design::Design;
use arc_solid::{Body, Box3};
use arc_syntax::Lines as _;
use serde::Serialize;

use super::{Output, body_items};
use crate::Outcome;

const CONTACT_TOL_MM: f64 = 0.1;
const NEAR_LIMIT_MM: f64 = 25.0;

#[derive(Clone, Debug, Serialize)]
pub(crate) struct MatingPair {
    pub(crate) a: String,
    pub(crate) b: String,
    pub(crate) status: String,
    pub(crate) distance_mm: f64,
    pub(crate) axis: String,
}

fn axis_gap(a0: f64, a1: f64, b0: f64, b1: f64) -> f64 {
    (a0 - b1).max(b0 - a1)
}

fn classify_pair(a: Box3, b: Box3) -> Option<(&'static str, f64, &'static str)> {
    let gx = axis_gap(a.low.x, a.high.x, b.low.x, b.high.x);
    let gy = axis_gap(a.low.y, a.high.y, b.low.y, b.high.y);
    let gz = axis_gap(a.low.z, a.high.z, b.low.z, b.high.z);
    let max_gap = gx.max(gy).max(gz);
    if max_gap > NEAR_LIMIT_MM {
        return None;
    }
    if max_gap < -CONTACT_TOL_MM {
        let (axis, depth) = if gx.abs() <= gy.abs() && gx.abs() <= gz.abs() {
            ("X", -gx)
        } else if gy.abs() <= gz.abs() {
            ("Y", -gy)
        } else {
            ("Z", -gz)
        };
        return Some(("overlap", (depth * 100.0).round() / 100.0, axis));
    }
    let (axis, gap) = if gx >= gy && gx >= gz {
        ("X", gx)
    } else if gy >= gz {
        ("Y", gy)
    } else {
        ("Z", gz)
    };
    if gap <= CONTACT_TOL_MM {
        Some(("contact", gap.max(0.0).round() / 1.0, axis))
    } else {
        Some(("clearance", (gap * 100.0).round() / 100.0, axis))
    }
}

fn find_pairs(items: &[(String, Box3, Option<String>)]) -> Vec<MatingPair> {
    let mut pairs = Vec::new();
    for (i, (name_a, box_a, _)) in items.iter().enumerate() {
        for (name_b, box_b, _) in items.iter().skip(i + 1) {
            if let Some((status, distance_mm, axis)) = classify_pair(*box_a, *box_b) {
                pairs.push(MatingPair {
                    a: name_a.clone(),
                    b: name_b.clone(),
                    status: status.to_owned(),
                    distance_mm,
                    axis: axis.to_owned(),
                });
            }
        }
    }
    let rank = |status: &str| match status {
        "overlap" => 0_u8,
        "contact" => 1_u8,
        _ => 2_u8,
    };
    pairs.sort_by(|x, y| {
        rank(&x.status)
            .cmp(&rank(&y.status))
            .then_with(|| x.distance_mm.total_cmp(&y.distance_mm))
            .then_with(|| x.a.cmp(&y.a))
    });
    pairs
}

pub(super) fn render_items(items: &[(String, Box3, Option<String>)], output: Output) -> Outcome {
    let pairs = find_pairs(items);
    if output == Output::Json {
        let body = serde_json::to_string_pretty(&pairs).map_err(|err| format!("{err}\n"))?;
        return Ok((format!("{body}\n"), true));
    }
    if pairs.is_empty() {
        return Ok((
            "mating: no adjacent solid pairs within 25 mm\n".to_owned(),
            true,
        ));
    }
    let mut out = String::new();
    out.line(format_args!("mating pairs ({}):", pairs.len()));
    for pair in &pairs {
        match pair.status.as_str() {
            "contact" => {
                out.line(format_args!(
                    "  {} <-> {}: contact along {}",
                    pair.a, pair.b, pair.axis
                ));
            }
            "overlap" => {
                out.line(format_args!(
                    "  {} <-> {}: overlap {:.2} mm along {}",
                    pair.a, pair.b, pair.distance_mm, pair.axis
                ));
            }
            _ => {
                out.line(format_args!(
                    "  {} <-> {}: clearance {:.2} mm along {}",
                    pair.a, pair.b, pair.distance_mm, pair.axis
                ));
            }
        }
    }
    Ok((out, true))
}

pub(super) fn render(design: &Design, bodies: &[Body], output: Output) -> Outcome {
    let items = body_items(design, bodies);
    render_items(&items, output)
}
