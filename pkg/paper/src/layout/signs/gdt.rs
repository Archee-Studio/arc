use std::collections::BTreeSet;

use crate::lower::{Node, Value};

pub(crate) use crate::layout::rules::standard::{StandardId, resolve as resolve_standard};
use crate::layout::signs::read::datum_bases;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct GdtIssue {
    pub(crate) rule: &'static str,
    pub(crate) path: String,
    pub(crate) message: String,
    pub(crate) fix: &'static str,
}

const FORM: [&str; 4] = ["straightness", "flatness", "roundness", "cylindricity"];
const NON_FOS_FORM: [&str; 3] = ["flatness", "roundness", "cylindricity"];
const RUNOUT: [&str; 2] = ["run-out", "total run-out"];
const ASME_WITHDRAWN: [&str; 2] = ["concentricity", "symmetry"];

const FIX_FORM_DATUM: &str =
    "remove `to` from form tolerances (straightness, flatness, roundness, cylindricity)";
const FIX_FORM_MATERIAL: &str =
    "remove `material` from flatness, roundness, and cylindricity tolerances";
const FIX_RUNOUT_MATERIAL: &str = "remove `material` from run-out and total run-out tolerances";
const FIX_RUNOUT_DATUM: &str =
    "add a datum reference such as `to = \"A\"` to the run-out tolerance";
const FIX_DRF_REPEAT: &str = "list each datum letter at most once in a datum reference frame";
const FIX_TIER_ORDER: &str =
    "set the lower refinement tier tolerance strictly smaller than the upper tier";
const FIX_ASME_WITHDRAWN: &str =
    "use position, run-out, or profile instead of concentricity or symmetry";

fn to_items(value: Option<&Value>) -> Vec<String> {
    let Some(value) = value else {
        return Vec::new();
    };
    let one = |item: &Value| match item {
        Value::Text(text) => Some(text.clone()),
        Value::Number(q) => Some(q.to_string()),
        _ => None,
    };
    match value {
        Value::List(items) => items.iter().filter_map(one).collect(),
        single => one(single).into_iter().collect(),
    }
}

fn datum_letters(items: &[String]) -> Vec<String> {
    items
        .iter()
        .flat_map(|item| datum_bases(item))
        .map(str::to_ascii_uppercase)
        .collect()
}

fn material_modifier(value: &Value) -> Option<char> {
    match value.field("material")?.text()?.trim() {
        "most" => Some('M'),
        "least" => Some('L'),
        _ => None,
    }
}

fn parse_magnitude(value: &Value) -> Option<f64> {
    match value {
        Value::Number(q) if q.base.is_finite() => Some(q.base),
        Value::Text(text) => {
            let trimmed = text.trim();
            let num_end = trimmed
                .find(|ch: char| !(ch.is_ascii_digit() || ch == '.' || ch == '-' || ch == '+'))
                .unwrap_or(trimmed.len());
            let number: f64 = trimmed.get(..num_end)?.parse().ok()?;
            let unit_raw = trimmed.get(num_end..)?.trim();
            let factor = match unit_raw {
                "" | "mm" => 1.0,
                "um" | "\u{00b5}m" | "\u{03bc}m" => 1e-3,
                "m" => 1e3,
                "cm" => 10.0,
                "in" => 25.4,
                _ => return None,
            };
            let scaled = number * factor;
            scaled.is_finite().then_some(scaled)
        }
        _ => None,
    }
}

fn check_repeated_datums(path: &str, name: &str, items: &[String], out: &mut Vec<GdtIssue>) {
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for letter in datum_letters(items) {
        if !seen.insert(letter.clone()) {
            out.push(GdtIssue {
                rule: "ISO-1101-16",
                path: path.to_owned(),
                message: format!(
                    "`{name}` repeats datum `{letter}` in the same datum reference frame"
                ),
                fix: FIX_DRF_REPEAT,
            });
        }
    }
}

type StackKey<'a> = (&'a str, &'a str, Option<bool>, bool);

fn check_node(node: &Node, standard: StandardId, out: &mut Vec<GdtIssue>) {
    let active = if node.hint("cad", "standard").is_some() {
        resolve_standard(node).standard
    } else {
        standard
    };
    let items = match node.hint("cad", "marks") {
        Some(Value::List(items)) => items.as_slice(),
        Some(one) => std::slice::from_ref(one),
        None => &[],
    };
    let mut stacks: Vec<(StackKey<'_>, Vec<f64>)> = Vec::new();
    for value in items {
        let Some(name) = value.field("tolerance").and_then(Value::text) else {
            continue;
        };
        let to = to_items(value.field("to"));
        let letters = datum_letters(&to);
        let modifier = material_modifier(value);
        let lower = value.field("lower").or_else(|| value.field("second"));

        if active == StandardId::Asme && ASME_WITHDRAWN.contains(&name) {
            out.push(GdtIssue {
                rule: "ASME-19",
                path: node.path.clone(),
                message: format!(
                    "ASME Y14.5-2018 withdrew concentricity and symmetry; use position, run-out, or profile (found `{name}`)"
                ),
                fix: FIX_ASME_WITHDRAWN,
            });
        }

        if FORM.contains(&name) && !letters.is_empty() {
            out.push(GdtIssue {
                rule: "ISO-1101-03",
                path: node.path.clone(),
                message: format!(
                    "form tolerance `{name}` must not reference a datum (found `{}`)",
                    letters.join(", ")
                ),
                fix: FIX_FORM_DATUM,
            });
        }

        if NON_FOS_FORM.contains(&name)
            && let Some(ch) = modifier.or_else(|| lower.and_then(material_modifier))
        {
            out.push(GdtIssue {
                rule: "ISO-1101-08",
                path: node.path.clone(),
                message: format!(
                    "form tolerance `{name}` must not carry material condition modifier `({ch})`"
                ),
                fix: FIX_FORM_MATERIAL,
            });
        }

        if RUNOUT.contains(&name) {
            if let Some(ch) = modifier.or_else(|| lower.and_then(material_modifier)) {
                out.push(GdtIssue {
                    rule: "ISO-1101-09",
                    path: node.path.clone(),
                    message: format!(
                        "`{name}` must not carry material condition modifier `({ch})`"
                    ),
                    fix: FIX_RUNOUT_MATERIAL,
                });
            }
            if letters.is_empty() {
                out.push(GdtIssue {
                    rule: "ISO-1101-09",
                    path: node.path.clone(),
                    message: format!("`{name}` must reference at least one datum"),
                    fix: FIX_RUNOUT_DATUM,
                });
            }
        }

        check_repeated_datums(&node.path, name, &to, out);
        let upper_val = value.field("value").and_then(parse_magnitude);

        if let Some(tier) = lower {
            let tier_to = to_items(tier.field("to"));
            check_repeated_datums(&node.path, name, &tier_to, out);
            let lower_val = tier.field("value").and_then(parse_magnitude);
            if let (Some(u), Some(l)) = (upper_val, lower_val)
                && l >= u - 1e-9
            {
                out.push(GdtIssue {
                    rule: "ISO-1101-13",
                    path: node.path.clone(),
                    message: format!(
                        "composite `{name}` lower tier ({l:.4} mm) must be strictly smaller than upper tier ({u:.4} mm)"
                    ),
                    fix: FIX_TIER_ORDER,
                });
            }
        } else if let Some(val) = upper_val {
            let face = value.field("face").and_then(Value::text).unwrap_or("side");
            let axis = value.field("axis").and_then(Value::flag);
            let all_around = value.field("all_around").and_then(Value::flag) == Some(true);
            let key = (face, name, axis, all_around);
            if let Some((_, bucket)) = stacks.iter_mut().find(|(known, _)| *known == key) {
                bucket.push(val);
            } else {
                stacks.push((key, vec![val]));
            }
        }
    }

    for ((face, name, _, _), values) in stacks {
        for pair in values.windows(2) {
            let [upper, lower] = pair else {
                continue;
            };
            if *lower >= *upper - 1e-9 {
                out.push(GdtIssue {
                    rule: "ISO-1101-13",
                    path: node.path.clone(),
                    message: format!(
                        "stacked `{name}` on `{face}` lower tier ({lower:.4} mm) must be strictly smaller than upper tier ({upper:.4} mm)"
                    ),
                    fix: FIX_TIER_ORDER,
                });
            }
        }
    }

    for child in &node.nodes {
        check_node(child, active, out);
    }
}

#[must_use]
pub(crate) fn gdt_issues(root: &Node) -> Vec<GdtIssue> {
    let mut out = Vec::new();
    let standard = resolve_standard(root).standard;
    check_node(root, standard, &mut out);
    out
}

pub(crate) fn notes(root: &Node) -> Vec<String> {
    gdt_issues(root)
        .into_iter()
        .map(|issue| format!("[{}] {}: {}", issue.rule, issue.path, issue.message))
        .collect()
}
