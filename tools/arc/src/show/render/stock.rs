use std::f64::consts::PI;

use arc_design::{Design, Node, Value};
use arc_mesh::skin_of;
use arc_solid::V3;
use serde::Serialize;

use super::parts::{Found, home, short};
use crate::show::weigh::{chain, dense};

const ROUND: f64 = 1.002;
const WASTE: f64 = 0.6;

#[derive(Debug, Serialize)]
pub(crate) struct Stock {
    pub(crate) size: String,
    pub(crate) kg: Option<f64>,
    pub(crate) cut_kg: Option<f64>,
    #[serde(skip)]
    pub(crate) cut_mm3: f64,
    pub(crate) mostly_cut: bool,
}

#[derive(Debug)]
pub(crate) struct Spec {
    pub(crate) name: String,
    pub(crate) material: Option<String>,
    pub(crate) heat: Option<String>,
    pub(crate) finish: Option<String>,
    pub(crate) coating: Option<String>,
    pub(crate) stock: Option<Stock>,
    pub(crate) mass: Option<f64>,
    pub(crate) area_m2: Option<f64>,
}

fn spans(points: &[V3]) -> Option<([f64; 3], [f64; 3])> {
    let first = points.first()?;
    let start = [first.x, first.y, first.z];
    Some(points.iter().fold((start, start), |(low, high), p| {
        let at = [p.x, p.y, p.z];
        let pick = |from: [f64; 3], by: fn(f64, f64) -> f64| {
            let [x, y, z] = from;
            let [a, b, c] = at;
            [by(x, a), by(y, b), by(z, c)]
        };
        (pick(low, f64::min), pick(high, f64::max))
    }))
}

fn bar(points: &[V3], low: [f64; 3], high: [f64; 3]) -> Option<(f64, f64)> {
    let turns: [fn(&V3) -> [f64; 3]; 3] = [
        |p| [p.x, p.y, p.z],
        |p| [p.y, p.z, p.x],
        |p| [p.z, p.x, p.y],
    ];
    let ends = |from: [f64; 3]| {
        let [x, y, z] = from;
        V3::new(x, y, z)
    };
    let bars = turns.iter().filter_map(|turn| {
        let ([from, a, b], [to, c, d]) = (turn(&ends(low)), turn(&ends(high)));
        let wide = (c - a).max(d - b);
        let (y, z) = (f64::midpoint(a, c), f64::midpoint(b, d));
        let reach = points.iter().map(|p| {
            let [_, v, w] = turn(p);
            (v - y).hypot(w - z)
        });
        let round = 2.0 * reach.fold(0.0, f64::max) <= wide * ROUND;
        round.then_some((wide, to - from))
    });
    bars.min_by(|a, b| (a.0 * a.0 * a.1).total_cmp(&(b.0 * b.0 * b.1)))
}

fn blank(points: &[V3], more: f64) -> Option<(String, f64)> {
    let (low, high) = spans(points)?;
    if let Some((d, length)) = bar(points, low, high) {
        let (d, length) = (d + more, length + more);
        let size = format!("round {d:.1} x {length:.1}");
        return Some((size, PI / 4.0 * d * d * length));
    }
    let mut sides: Vec<f64> = low.iter().zip(high).map(|(a, b)| b - a + more).collect();
    sides.sort_by(|a, b| b.total_cmp(a));
    let text: Vec<String> = sides.iter().map(|side| format!("{side:.1}")).collect();
    Some((text.join(" x "), sides.iter().product()))
}

fn said(node: &Node, name: &str) -> Option<String> {
    let text = node.fact(name)?.text()?.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

pub(crate) fn hinted(node: &Node, name: &str) -> Option<String> {
    let text = node.hint("cad", name)?.text()?.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

fn treated(node: &Node) -> Option<String> {
    if node.hint("cad", "heat").and_then(Value::flag) == Some(false) {
        return None;
    }
    let treatment = || said(node.nodes.iter().find(|node| node.name == "heat")?, "words");
    let hard = || {
        let hard = node.fact("hardness")?.number()?.base;
        Some(format!("hardness at least {hard} HB"))
    };
    let text = hinted(node, "heat").or_else(treatment).or_else(hard)?;
    (!text.starts_with("as ")).then_some(text)
}

pub(crate) fn handed(whole: &Design, name: &str) -> Option<Design> {
    let mut part = whole.part(name)?;
    arc_cad::handed(whole, &mut part);
    Some(part)
}

pub(crate) fn spec(whole: &Design, one: &Found<'_>, allowance: f64) -> Spec {
    let root = &whole.root;
    let path = one.node.path.as_str();
    let line = chain(root, path);
    let own = line.get(1..).filter(|own| !own.is_empty()).unwrap_or(&line);
    let told = |name: &str| own.iter().rev().find_map(|node| said(node, name));
    let material = line.iter().rev().find_map(|node| said(node, "material"));
    let name = short(root, path);
    let part = handed(whole, name);
    let part = part.as_ref().map_or(one.node, |part| &part.root);
    let density = dense(&line);
    let skin = skin_of(&home(one)).ok();
    let weight = skin.as_ref().map(arc_mesh::Skin::weight);
    let stock = skin
        .as_ref()
        .zip(weight.as_ref())
        .and_then(|(skin, weight)| {
            let (size, whole) = blank(&skin.points, allowance)?;
            let cut_mm3 = (whole - weight.volume).max(0.0);
            Some(Stock {
                size,
                kg: density.map(|density| whole * density),
                cut_kg: density.map(|density| cut_mm3 * density),
                cut_mm3,
                mostly_cut: cut_mm3 > whole * WASTE,
            })
        });
    let given = one.node.fact("mass").and_then(Value::number);
    let weighed = weight.as_ref().zip(density).map(|(w, d)| w.volume * d);
    Spec {
        name: if name.is_empty() { &root.name } else { name }.to_owned(),
        material,
        heat: treated(part),
        finish: told("finish"),
        coating: told("coating"),
        stock,
        mass: given.map(|mass| mass.base).or(weighed),
        area_m2: weight.map(|weight| weight.area / 1e6),
    }
}
