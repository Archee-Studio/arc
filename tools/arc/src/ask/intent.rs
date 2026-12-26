use std::collections::{HashMap, HashSet};

use arc_design::{Design, Node, Value};
use arc_syntax::Basis;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StandardProfile {
    #[default]
    Iso1101,
    AsmeY145,
    Iso2768M,
    Iso2768F,
    Tcvn,
}

impl StandardProfile {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Iso1101 => "ISO 1101",
            Self::AsmeY145 => "ASME Y14.5",
            Self::Iso2768M => "ISO 2768-m",
            Self::Iso2768F => "ISO 2768-f",
            Self::Tcvn => "TCVN 5705",
        }
    }

    #[must_use]
    pub const fn fit_clause(self) -> &'static str {
        match self {
            Self::AsmeY145 => "ASME B4.2",
            Self::Tcvn => "TCVN 2244",
            Self::Iso1101 | Self::Iso2768M | Self::Iso2768F => "ISO 286-1",
        }
    }

    #[must_use]
    pub const fn datum_clause(self) -> &'static str {
        match self {
            Self::AsmeY145 => "ASME Y14.5 §7",
            Self::Tcvn => "TCVN 5705",
            Self::Iso1101 | Self::Iso2768M | Self::Iso2768F => "ISO 5459",
        }
    }

    #[must_use]
    pub const fn general_tol_clause(self) -> &'static str {
        match self {
            Self::AsmeY145 => "ASME Y14.5 §4",
            Self::Iso2768F => "ISO 2768-f",
            Self::Tcvn => "TCVN 2244",
            Self::Iso1101 | Self::Iso2768M => "ISO 2768-m",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DatumSpec {
    pub label: String,
    pub target: String,
    pub role: String,
    pub rationale: String,
    pub clause: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MatingFitSpec {
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nominal_mm: Option<f64>,
    pub fit: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mate: Option<String>,
    pub rationale: String,
    pub clause: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CriticalSurfaceSpec {
    pub path: String,
    pub requirement: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tolerance: Option<String>,
    pub rationale: String,
    pub clause: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalloutRationale {
    pub path: String,
    pub value: String,
    pub origin_basis: String,
    pub rationale: String,
    pub clause: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FunctionalSpec {
    pub file: String,
    pub part: String,
    pub standard_profile: StandardProfile,
    pub datums: Vec<DatumSpec>,
    pub mating_fits: Vec<MatingFitSpec>,
    pub critical_surfaces: Vec<CriticalSurfaceSpec>,
    pub callouts: Vec<CalloutRationale>,
    pub open_checks: usize,
    pub total_checks: usize,
}

fn datum_label(index: usize) -> String {
    let letters = ["A", "B", "C", "D", "E", "F"];
    letters
        .get(index)
        .copied()
        .map_or_else(|| format!("D{}", index + 1), str::to_owned)
}

fn value_text(value: &Value) -> String {
    match value {
        Value::Number(qty) => {
            let num = arc_syntax::format_number(qty.base);
            let unit = qty.unit.as_deref().unwrap_or("");
            let fit = qty.fit.as_deref().unwrap_or("");
            match (unit.is_empty(), fit.is_empty()) {
                (true, true) => num,
                (false, true) => format!("{num} {unit}"),
                (true, false) => format!("{num} {fit}"),
                (false, false) => format!("{num} {unit} {fit}"),
            }
        }
        Value::Text(text) => text.clone(),
        Value::Flag(flag) => flag.to_string(),
        Value::List(items) => format!("[{} items]", items.len()),
        Value::Record(fields) => format!("{{{}}}", fields.len()),
        Value::Thing { path, .. } => path.clone(),
    }
}

fn contains_ascii_ci(haystack: &str, needle: &[u8]) -> bool {
    let hay = haystack.as_bytes();
    if needle.is_empty() {
        return true;
    }
    if needle.len() > hay.len() {
        return false;
    }
    hay.windows(needle.len())
        .any(|window| window.eq_ignore_ascii_case(needle))
}

fn contains_ci(haystack: &str, needle_ascii: &str) -> bool {
    if haystack.is_ascii() {
        contains_ascii_ci(haystack, needle_ascii.as_bytes())
    } else {
        haystack.to_lowercase().contains(needle_ascii)
    }
}

fn is_critical_name(name: &str) -> bool {
    if name.is_ascii() {
        name.eq_ignore_ascii_case("d")
            || name.eq_ignore_ascii_case("diameter")
            || name.eq_ignore_ascii_case("bore")
            || name.eq_ignore_ascii_case("outer_d")
            || name.eq_ignore_ascii_case("length")
            || name.eq_ignore_ascii_case("width")
            || name.eq_ignore_ascii_case("thickness")
    } else {
        let lower = name.to_lowercase();
        matches!(
            lower.as_str(),
            "d" | "diameter" | "bore" | "outer_d" | "length" | "width" | "thickness"
        )
    }
}

fn f64_eq_key(value: f64) -> Option<u64> {
    if value.is_nan() {
        return None;
    }
    let bits = value.to_bits();
    let neg_zero = (-0.0_f64).to_bits();
    Some(if bits == neg_zero {
        0.0_f64.to_bits()
    } else {
        bits
    })
}

fn join_path(node_path: &str, fact_name: &str) -> String {
    let mut out = String::with_capacity(node_path.len() + 1 + fact_name.len());
    out.push_str(node_path);
    out.push('.');
    out.push_str(fact_name);
    out
}

fn build_first_mates(design: &Design) -> HashMap<&str, Option<&str>> {
    let mut first_mate: HashMap<&str, Option<&str>> =
        HashMap::with_capacity(design.meets.len().saturating_mul(2));
    for group in &design.meets {
        let Some(first) = group.first().map(String::as_str) else {
            continue;
        };
        let second = group.iter().map(String::as_str).find(|item| *item != first);
        for item in group {
            let key = item.as_str();
            first_mate.entry(key).or_insert_with(
                || {
                    if key == first { second } else { Some(first) }
                },
            );
        }
    }
    first_mate
}

fn node_is_primary_datum(node: &Node, carriers: &HashSet<&str>) -> bool {
    node.host.is_none()
        || carriers.contains(node.path.as_str())
        || matches!(node.of.as_str(), "cylinder" | "box")
        || contains_ci(&node.name, "base")
        || contains_ci(&node.name, "datum")
}

#[must_use]
pub fn extract_functional_spec(design: &Design, profile: StandardProfile) -> FunctionalSpec {
    let mut datums: Vec<DatumSpec> = Vec::with_capacity(3);
    let mut mating_fits: Vec<MatingFitSpec> = Vec::new();
    let mut critical_surfaces: Vec<CriticalSurfaceSpec> = Vec::new();
    let mut callouts: Vec<CalloutRationale> = Vec::new();

    let carriers: HashSet<&str> = design
        .root
        .walk()
        .filter_map(|node| node.host.as_deref())
        .collect();
    let first_mate = build_first_mates(design);
    let mut seen_fits: HashSet<(&str, u64, Option<&str>)> = HashSet::new();

    for node in design.root.walk() {
        if datums.len() < 3 && node_is_primary_datum(node, &carriers) {
            let label = datum_label(datums.len());
            let role = match datums.len() {
                0 => "primary",
                1 => "secondary",
                _ => "tertiary",
            };
            datums.push(DatumSpec {
                label,
                target: node.path.clone(),
                role: role.to_owned(),
                rationale: format!(
                    "Anchors {} assembly degree of freedom via {}",
                    role, node.of
                ),
                clause: profile.datum_clause().to_owned(),
            });
        }

        let mate_ref = first_mate.get(node.path.as_str()).copied().flatten();
        for fact in &node.facts {
            if fact.hidden {
                continue;
            }
            let emit_callout = matches!(
                fact.value,
                Value::Number(_) | Value::Text(_) | Value::Flag(_)
            );
            let qty_opt = match &fact.value {
                Value::Number(qty) => Some(qty),
                _ => None,
            };
            let is_critical = qty_opt.is_some() && is_critical_name(&fact.name);
            let emit_fit = qty_opt
                .and_then(|qty| qty.fit.as_deref().map(|fit| (qty.base, fit)))
                .filter(|(base, fit)| {
                    let key = f64_eq_key(*base).map(|bits| (*fit, bits, mate_ref));
                    let already =
                        node.solid && key.is_some_and(|fit_key| seen_fits.contains(&fit_key));
                    if !already && let Some(fit_key) = key {
                        seen_fits.insert(fit_key);
                    }
                    !already
                });
            if !emit_callout && !is_critical && emit_fit.is_none() {
                continue;
            }

            let path = join_path(&node.path, &fact.name);
            let rationale = fact.origin.as_ref().map_or_else(
                || format!("Derived from {}", fact.formula),
                |origin| origin.reason.clone(),
            );
            let shown_value = value_text(&fact.value);
            let clause = match qty_opt {
                Some(qty) if qty.fit.is_some() => profile.fit_clause(),
                _ => profile.general_tol_clause(),
            };
            if let Some((base, fit)) = emit_fit {
                mating_fits.push(MatingFitSpec {
                    path: path.clone(),
                    nominal_mm: Some(base),
                    fit: fit.to_owned(),
                    mate: mate_ref.map(str::to_owned),
                    rationale: format!("ISO tolerance band {fit} on nominal {base}"),
                    clause: profile.fit_clause().to_owned(),
                });
            }
            if is_critical && let Some(qty) = qty_opt {
                if emit_callout {
                    let basis = fact
                        .origin
                        .as_ref()
                        .map_or(Basis::Assumed, |origin| origin.basis);
                    callouts.push(CalloutRationale {
                        path: path.clone(),
                        value: shown_value.clone(),
                        origin_basis: basis.text().to_owned(),
                        rationale: rationale.clone(),
                        clause: clause.to_owned(),
                    });
                }
                critical_surfaces.push(CriticalSurfaceSpec {
                    path,
                    requirement: format!("{} = {shown_value}", fact.name),
                    tolerance: qty.fit.clone(),
                    rationale,
                    clause: clause.to_owned(),
                });
            } else if emit_callout {
                let basis = fact
                    .origin
                    .as_ref()
                    .map_or(Basis::Assumed, |origin| origin.basis);
                callouts.push(CalloutRationale {
                    path,
                    value: shown_value,
                    origin_basis: basis.text().to_owned(),
                    rationale,
                    clause: clause.to_owned(),
                });
            }
        }
    }

    for check in &design.checks {
        if !check.pass {
            critical_surfaces.push(CriticalSurfaceSpec {
                path: check.path.clone(),
                requirement: check.test.clone(),
                tolerance: None,
                rationale: check.say.clone().unwrap_or_else(|| check.detail.clone()),
                clause: profile.label().to_owned(),
            });
        }
    }

    let open_checks = design.checks.iter().filter(|check| !check.pass).count();
    let total_checks = design.checks.len();

    FunctionalSpec {
        file: design.file.clone(),
        part: design.root.name.clone(),
        standard_profile: profile,
        datums,
        mating_fits,
        critical_surfaces,
        callouts,
        open_checks,
        total_checks,
    }
}

#[cfg(test)]
#[path = "intent.test.rs"]
mod tests;
