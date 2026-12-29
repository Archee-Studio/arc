use serde::{Deserialize, Serialize};

use super::{Inference, InferredFrom};
use crate::fit::{FitClass, mate_fit};
use crate::model::{Fact, Node};
use crate::value::{Quantity, Value};

const MATING_KEYS: [&str; 4] = ["d", "outside", "bore", "thread"];
const DEFAULT_BEARING_RA_UM: f64 = 1.6;
const FILLET_MARGIN_RATIO: f64 = 0.8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MateClass {
    RollingBearing,
    Shaft,
    Bore,
    Cover,
    Seal,
    Other,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MateSpec {
    pub mover: String,
    pub host: String,
    pub fit: Option<String>,
    pub ra_um: Option<f64>,
    pub fillet_max_mm: Option<f64>,
    pub clearance_class: Option<String>,
}

fn has_keyword(text: &str, words: &[&str]) -> bool {
    let lower = text.to_ascii_lowercase();
    words.iter().any(|word| lower.contains(word))
}

#[must_use]
pub fn classify_node(node: &Node) -> MateClass {
    let role = node.role.as_deref().unwrap_or("");
    let of = node.of.as_str();
    let name = node.name.as_str();
    if has_keyword(of, &["bearing", "brg"])
        || has_keyword(role, &["bearing", "rolling"])
        || has_keyword(name, &["bearing", "brg"])
    {
        return MateClass::RollingBearing;
    }
    if has_keyword(of, &["seal", "lip_seal", "o_ring"]) || has_keyword(role, &["seal"]) {
        return MateClass::Seal;
    }
    if has_keyword(of, &["cover", "cap", "lid"]) || has_keyword(role, &["cover", "cap"]) {
        return MateClass::Cover;
    }
    if has_keyword(of, &["shaft", "spindle", "pin", "axle", "journal"])
        || has_keyword(role, &["shaft", "rotating"])
    {
        return MateClass::Shaft;
    }
    if has_keyword(of, &["housing", "bore", "boss", "wall", "seat"])
        || has_keyword(role, &["bore", "housing"])
        || (node.cut && node.of == "cylinder")
    {
        return MateClass::Bore;
    }
    MateClass::Other
}

fn fact_value<'a>(node: &'a Node, key: &str) -> Option<&'a Value> {
    node.facts
        .iter()
        .find(|fact| fact.name == key)
        .map(|fact| &fact.value)
}

fn fact_length_mm(node: &Node, key: &str) -> Option<f64> {
    let q = fact_value(node, key)?.number()?;
    if q.dims == [6, 0, 0, 0, 0] || q.dims == [0; 5] {
        Some(q.base)
    } else {
        None
    }
}

fn has_explicit_fact(node: &Node, key: &str) -> bool {
    node.facts.iter().any(|fact| {
        fact.name == key
            && !matches!(fact.formula.trim(), "" | "?")
            && !matches!(&fact.value, Value::Text(t) if t == "?")
    })
}

fn set_inferred_fact(node: &mut Node, key: &str, value: Value, note: &str) {
    if let Some(existing) = node.facts.iter_mut().find(|fact| fact.name == key) {
        existing.value = value;
        existing.formula = format!("inferred({note})");
        return;
    }
    node.facts.push(Fact {
        name: key.to_owned(),
        value,
        formula: format!("inferred({note})"),
        input: true,
        hidden: false,
        file: String::new(),
        line: 0,
        spot: None,
        origin: None,
        rests: Vec::new(),
    });
}

fn short_child_name<'a>(parent_path: &str, host_path: &'a str) -> Option<&'a str> {
    let rest = host_path
        .strip_prefix(parent_path)
        .and_then(|s| s.strip_prefix('.'))
        .unwrap_or(host_path);
    rest.split('.').next().filter(|s| !s.is_empty())
}

fn host_mating_value(host: &Node, key: &str) -> Option<Value> {
    if let Some(val) = fact_value(host, key)
        && !matches!(val, Value::Text(t) if t == "?")
    {
        return Some(val.clone());
    }
    match key {
        "bore" => fact_value(host, "d").cloned(),
        "d" => fact_value(host, "bore")
            .or_else(|| fact_value(host, "outside"))
            .cloned(),
        "outside" => fact_value(host, "d").cloned(),
        _ => None,
    }
}

pub fn infer_join_props(parent: &mut Node, out: &mut Vec<Inference>) {
    let count = parent.nodes.len();
    if count < 2 {
        return;
    }
    let parent_path = parent.path.clone();
    let mut updates: Vec<(usize, String, Value, String)> = Vec::new();
    for idx in 0..count {
        let Some(host_raw) = parent.nodes.get(idx).and_then(|n| n.host.as_deref()) else {
            continue;
        };
        let Some(host_name) = short_child_name(&parent_path, host_raw) else {
            continue;
        };
        let Some(host_idx) = parent.nodes.iter().position(|n| n.name == host_name) else {
            continue;
        };
        if host_idx == idx {
            continue;
        }
        let Some(mover) = parent.nodes.get(idx) else {
            continue;
        };
        let Some(host) = parent.nodes.get(host_idx) else {
            continue;
        };
        for key in MATING_KEYS {
            let needs_prop = !has_explicit_fact(mover, key)
                && mover.facts.iter().any(|f| {
                    f.name == key
                        && (matches!(f.formula.trim(), "" | "?")
                            || matches!(&f.value, Value::Text(t) if t == "?"))
                });
            let omitted_on_cover_or_seal = !has_explicit_fact(mover, key)
                && matches!(classify_node(mover), MateClass::Cover | MateClass::Seal)
                && ((key == "d" && matches!(classify_node(host), MateClass::RollingBearing))
                    || (key == "bore" && matches!(classify_node(host), MateClass::Shaft)));
            if !needs_prop && !omitted_on_cover_or_seal {
                continue;
            }
            if let Some(val) = host_mating_value(host, key) {
                let note = format!("propagated `{key}` from `{}`", host.path);
                updates.push((idx, key.to_owned(), val, note));
            }
        }
    }
    for (idx, key, val, note) in updates {
        if let Some(mover) = parent.nodes.get_mut(idx) {
            set_inferred_fact(mover, &key, val.clone(), &note);
            out.push(Inference {
                path: mover.path.clone(),
                field: key,
                value: val,
                from: InferredFrom::JoinProp,
                note,
            });
        }
    }
}

fn fit_class_label(class: FitClass) -> &'static str {
    match class {
        FitClass::Clearance => "clearance",
        FitClass::Transition => "transition",
        FitClass::Interference => "interference",
    }
}

pub fn infer_mate_fits(parent: &mut Node, out: &mut Vec<Inference>) {
    let count = parent.nodes.len();
    if count < 2 {
        return;
    }
    let parent_path = parent.path.clone();
    let mut updates: Vec<(usize, String, Value, String)> = Vec::new();
    for idx in 0..count {
        let Some(host_raw) = parent.nodes.get(idx).and_then(|n| n.host.as_deref()) else {
            continue;
        };
        let Some(host_name) = short_child_name(&parent_path, host_raw) else {
            continue;
        };
        let Some(host_idx) = parent.nodes.iter().position(|n| n.name == host_name) else {
            continue;
        };
        if host_idx == idx {
            continue;
        }
        let Some(mover) = parent.nodes.get(idx) else {
            continue;
        };
        let Some(host) = parent.nodes.get(host_idx) else {
            continue;
        };
        let pair = (classify_node(mover), classify_node(host));
        let (target_idx, fit_code, corner_src) = match pair {
            (MateClass::RollingBearing, MateClass::Shaft) => (idx, "k6", mover),
            (MateClass::Shaft, MateClass::RollingBearing) => (idx, "k6", host),
            (MateClass::RollingBearing, MateClass::Bore) => (idx, "H7", mover),
            (MateClass::Bore, MateClass::RollingBearing) => (idx, "H7", host),
            _ => continue,
        };
        let Some(target) = parent.nodes.get(target_idx) else {
            continue;
        };
        let nom_mm = fact_length_mm(corner_src, "d")
            .or_else(|| fact_length_mm(corner_src, "bore"))
            .or_else(|| fact_length_mm(target, "d"));
        let class_note = match (fit_code, nom_mm) {
            ("k6" | "H7", Some(d)) => mate_fit(d, "H7", d, "k6")
                .map(|m| format!(" ({})", fit_class_label(m.kind)))
                .unwrap_or_default(),
            _ => String::new(),
        };
        if !has_explicit_fact(target, "fit") {
            let note = format!("ISO 286 default `{fit_code}` for bearing mate{class_note}");
            updates.push((
                target_idx,
                "fit".to_owned(),
                Value::Text(fit_code.to_owned()),
                note,
            ));
        }
        if !has_explicit_fact(target, "ra") {
            let ra = Value::Number(Quantity::plain(DEFAULT_BEARING_RA_UM));
            let note = "default Ra 1.6 um surface finish for bearing seat".to_owned();
            updates.push((target_idx, "ra".to_owned(), ra, note));
        }
        if !has_explicit_fact(target, "shoulder_fillet")
            && let Some(corner) = fact_length_mm(corner_src, "corner")
            && corner > 0.0
        {
            let fillet_mm = corner * FILLET_MARGIN_RATIO;
            let val = Value::Number(Quantity::length(fillet_mm));
            let note = format!("shoulder fillet < bearing corner ({corner:.2} mm)");
            updates.push((target_idx, "shoulder_fillet".to_owned(), val, note));
        }
    }
    for (idx, key, val, note) in updates {
        if let Some(target) = parent.nodes.get_mut(idx) {
            set_inferred_fact(target, &key, val.clone(), &note);
            out.push(Inference {
                path: target.path.clone(),
                field: key,
                value: val,
                from: InferredFrom::MateFit,
                note,
            });
        }
    }
}

#[must_use]
pub fn mesh_center_distance(module_mm: f64, z1: f64, z2: f64, helix_angle_rad: f64) -> Option<f64> {
    if !module_mm.is_finite()
        || !z1.is_finite()
        || !z2.is_finite()
        || !helix_angle_rad.is_finite()
        || module_mm <= 0.0
        || z1 <= 0.0
        || z2 <= 0.0
    {
        return None;
    }
    let cos_beta = helix_angle_rad.cos();
    if cos_beta.abs() < 1e-6 {
        return None;
    }
    let dist = module_mm * (z1 + z2) / (2.0 * cos_beta.abs());
    dist.is_finite().then_some(dist)
}
