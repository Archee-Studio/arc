use arc_solid::V3;

use super::{ContractFinding, ContractKind, ContractSeverity, terms};
use crate::model::{Design, Node};
use crate::value::Value;
use arc_syntax::unit;

pub const HEAVY_MASS_KG: f64 = 25.0;
const SUMP_LOW_FRAC: f64 = 0.35;

fn mass_kg(value: &Value, name_hint: &str) -> Option<f64> {
    let qty = value.number()?;
    if !qty.base.is_finite() {
        return None;
    }
    if unit("kg").is_some_and(|u| qty.dims == u.dims) {
        Some(qty.base)
    } else if qty.dims == [0; 5] {
        let low = name_hint.to_ascii_lowercase();
        Some(if low.ends_with("_g") {
            qty.base / 1000.0
        } else {
            qty.base
        })
    } else {
        None
    }
}

fn is_oil_medium(value: &Value) -> bool {
    match value {
        Value::Flag(flag) => *flag,
        Value::Text(text) => matches!(
            text.to_ascii_lowercase().as_str(),
            "oil" | "liquid" | "hydraulic" | "coolant"
        ),
        Value::Record(_) => matches!(
            value
                .field("kind")
                .and_then(Value::text)
                .unwrap_or("oil")
                .to_ascii_lowercase()
                .as_str(),
            "oil" | "liquid" | "hydraulic" | "coolant"
        ),
        Value::List(items) => items.iter().any(is_oil_medium),
        _ => false,
    }
}

fn matches_any<S: AsRef<str>>(node: &Node, words: &[S]) -> bool {
    let n = node.name.to_ascii_lowercase();
    let o = node.of.to_ascii_lowercase();
    let r = node.role.as_deref().unwrap_or("").to_ascii_lowercase();
    words.iter().any(|w| {
        let w = w.as_ref();
        n.contains(w) || o.contains(w) || r.contains(w)
    })
}

pub(crate) fn is_seal_like(node: &Node) -> bool {
    node.hint("cad", "rolling").and_then(Value::text) == Some("seal")
        || matches_any(node, &["seal", "gasket", "oring", "o_ring"])
}

fn is_drain_like(node: &Node) -> bool {
    matches_any(node, &["drain", "oil_plug", "sump_plug"])
}

fn node_z_range(node: &Node) -> Option<(f64, f64)> {
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for child in node.walk() {
        if let Some(frame) = &child.frame {
            let [_, _, z] = frame.origin;
            lo = lo.min(z);
            hi = hi.max(z);
        }
        for piece in &child.pieces {
            if !piece.cut {
                let z = piece.pose.apply(V3::new(0.0, 0.0, 0.0)).z;
                lo = lo.min(z);
                hi = hi.max(z);
            }
        }
    }
    (lo.is_finite() && hi.is_finite()).then_some((lo, hi))
}

#[must_use]
pub fn check_wet_enclosure(design: &Design) -> Vec<ContractFinding> {
    let t = terms();
    let mut out = Vec::new();
    for node in design.root.walk() {
        let oil_medium = node.hint("cad", "medium").is_some_and(is_oil_medium)
            || node.hint("cad", "oil").is_some_and(is_oil_medium);
        if !oil_medium {
            continue;
        }
        let has_rotating = node.walk().skip(1).any(|child| {
            matches!(
                child.hint("cad", "rolling").and_then(Value::text),
                Some("ball" | "taper" | "cylinder")
            ) || matches_any(child, &t.rotary_words)
        });
        let has_seal = node
            .walk()
            .skip(1)
            .any(|child| !child.cut && is_seal_like(child));
        if has_rotating && !has_seal {
            out.push(ContractFinding {
                kind: ContractKind::WetHousing,
                severity: ContractSeverity::Error,
                part: node.path.clone(),
                message: format!(
                    "oil-filled enclosure `{}` has rotary/rolling exits without a rotary seal",
                    node.path
                ),
                fix: format!(
                    "add a rotary lip/oil seal on each rotary exit of `{}` or use grease",
                    node.path
                ),
                machine_fix: None,
            });
        }
        let drains: Vec<&Node> = node
            .walk()
            .skip(1)
            .filter(|child| is_drain_like(child))
            .collect();
        if drains.is_empty() {
            out.push(ContractFinding {
                kind: ContractKind::WetHousing,
                severity: ContractSeverity::Error,
                part: node.path.clone(),
                message: format!(
                    "oil-filled enclosure `{}` lacks a drain opening/plug near lowest sump Z",
                    node.path
                ),
                fix: format!(
                    "add a threaded drain plug at the lowest sump wall of `{}`",
                    node.path
                ),
                machine_fix: None,
            });
        } else if let Some((z_lo, z_hi)) = node_z_range(node)
            && z_hi - z_lo > 1.0
        {
            let limit = SUMP_LOW_FRAC.mul_add(z_hi - z_lo, z_lo);
            let low_drain = drains.iter().any(|drain| {
                drain.frame.as_ref().map_or_else(
                    || drain.poses.first().is_none_or(|p| p.at.z <= limit),
                    |f| {
                        let [_, _, z] = f.origin;
                        z <= limit
                    },
                )
            });
            if !low_drain {
                out.push(ContractFinding {
                    kind: ContractKind::WetHousing,
                    severity: ContractSeverity::Error,
                    part: node.path.clone(),
                    message: format!(
                        "drain opening on oil-filled enclosure `{}` sits above lower sump zone",
                        node.path
                    ),
                    fix: format!("move drain plug below z={limit:.1} mm on `{}`", node.path),
                    machine_fix: None,
                });
            }
        }
    }
    out
}

fn total_mass_kg(design: &Design) -> Option<f64> {
    for name in ["total_mass", "asm_mass", "mass", "weight", "mass_kg"] {
        if let Some(val) = design.root.fact(name).and_then(|v| mass_kg(v, name)) {
            return Some(val);
        }
    }
    let mut sum = 0.0;
    let mut saw_any = false;
    for child in &design.root.nodes {
        for name in ["mass", "mass_kg", "weight"] {
            if let Some(val) = child.fact(name).and_then(|v| mass_kg(v, name)) {
                let copies = f64::from(u32::try_from(child.poses.len().max(1)).unwrap_or(u32::MAX));
                sum += val * copies;
                saw_any = true;
                break;
            }
        }
    }
    saw_any.then_some(sum)
}

fn is_lifting_node(node: &Node) -> bool {
    node.hint("cad", "lift").and_then(Value::flag) == Some(true)
        || matches_any(node, &terms().lifting_words)
}

#[must_use]
pub fn check_lifting_points(design: &Design) -> Vec<ContractFinding> {
    let Some(mass) = total_mass_kg(design) else {
        return Vec::new();
    };
    if mass <= HEAVY_MASS_KG {
        return Vec::new();
    }
    let has_feature = design
        .root
        .walk()
        .any(|node| !node.cut && is_lifting_node(node));
    let has_check = design.checks.iter().any(|check| {
        let joined = format!(
            "{} {} {} {}",
            check.label.as_deref().unwrap_or(""),
            check.test,
            check.detail,
            check.say.as_deref().unwrap_or("")
        )
        .to_ascii_lowercase();
        terms()
            .lifting_check_words
            .iter()
            .any(|w| joined.contains(w.as_str()))
    });
    if has_feature || has_check {
        return Vec::new();
    }
    vec![ContractFinding {
        kind: ContractKind::LiftingPoint,
        severity: ContractSeverity::Error,
        part: design.root.path.clone(),
        message: format!(
            "heavy assembly `{}` ({mass:.1} kg > {HEAVY_MASS_KG:.0} kg) lacks a lifting point or check",
            design.root.path
        ),
        fix: "add a lifting eye/lug/pad feature or lifting check for assemblies over 25 kg"
            .to_owned(),
        machine_fix: None,
    }]
}
