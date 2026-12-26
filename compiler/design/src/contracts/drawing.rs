use std::collections::BTreeSet;

use arc_syntax::MachineFix;

use super::assembly::is_locating_pin;
use super::environment::is_seal_like;
use super::{ContractFinding, ContractKind, ContractSeverity, terms};
use crate::model::{Design, Node};
use crate::value::Value;

#[must_use]
pub fn missing_balloon_fixes(
    missing: &[usize],
    part_names: &[(usize, String)],
    view: &str,
    anchor: [f64; 2],
    file: &str,
) -> Vec<ContractFinding> {
    let [x, y_base] = anchor;
    missing
        .iter()
        .enumerate()
        .map(|(idx, &item_no)| {
            let part_label = part_names
                .iter()
                .find(|(num, _)| *num == item_no)
                .map_or_else(|| format!("item_{item_no}"), |(_, name)| name.clone());
            let y = f64::from(u32::try_from(idx).unwrap_or(u32::MAX)).mul_add(12.0, y_base);
            let replacement =
                format!("{{ item = {item_no}, view = \"{view}\", at = [{x:.1} mm, {y:.1} mm] }}");
            ContractFinding {
                kind: ContractKind::BalloonBijection,
                severity: ContractSeverity::Error,
                part: part_label.clone(),
                message: format!(
                    "FV42: BOM item {item_no} (`{part_label}`) has 0 placed balloons on sheet"
                ),
                fix: format!("place balloon {item_no} on view `{view}` at [{x:.1}, {y:.1}] mm"),
                machine_fix: Some(MachineFix {
                    title: format!("place balloon {item_no} on `{view}`"),
                    file: file.to_owned(),
                    start: 0,
                    end: 0,
                    replacement,
                }),
            }
        })
        .collect()
}

#[must_use]
pub fn balloon_fix_from_report(
    missing: &[usize],
    file: &str,
    view: &str,
    anchor: [f64; 2],
) -> Vec<ContractFinding> {
    missing_balloon_fixes(missing, &[], view, anchor, file)
}

fn joint_category(node: &Node) -> Option<&'static str> {
    let t = terms();
    let n = node.name.to_ascii_lowercase();
    let o = node.of.to_ascii_lowercase();
    let r = node.role.as_deref().unwrap_or("").to_ascii_lowercase();
    let has = |word: &str| n.contains(word) || o.contains(word) || r.contains(word);
    if t.fastener_words.iter().any(|w| has(w)) {
        (!t.fastener_exclude_words.iter().any(|w| has(w))).then_some(t.fastener_label.as_str())
    } else if has("nut") && !has("nut_plate") {
        Some("nut")
    } else if is_locating_pin(node) {
        Some("pin")
    } else if (has("key") && !t.key_exclude_words.iter().any(|w| has(w))) || has("woodruff") {
        Some("key")
    } else if t.ring_words.iter().any(|w| has(w)) {
        Some("ring")
    } else if is_seal_like(node) {
        Some("seal")
    } else if node.hint("cad", "rolling").is_some() || has(&t.rolling_word) {
        Some(t.rolling_word.as_str())
    } else {
        None
    }
}

fn collect_excluded_names(val: &Value, out: &mut BTreeSet<String>) {
    let push_list = |record: &Value, target: &mut BTreeSet<String>| {
        if let Some(Value::List(names)) = record.field("exclude") {
            for name in names {
                if let Some(text) = name.text() {
                    target.insert(text.to_ascii_lowercase());
                }
            }
        }
    };
    match val {
        Value::List(items) => {
            for item in items {
                push_list(item, out);
            }
        }
        Value::Record(_) => push_list(val, out),
        _ => {}
    }
}

#[must_use]
pub fn check_joint_visibility(design: &Design) -> Vec<ContractFinding> {
    let mut categories: BTreeSet<&'static str> = BTreeSet::new();
    let mut cat_names: Vec<(&'static str, String)> = Vec::new();
    for node in design.root.walk().skip(1) {
        if node.cut {
            continue;
        }
        if let Some(cat) = joint_category(node) {
            categories.insert(cat);
            cat_names.push((cat, node.name.to_ascii_lowercase()));
        }
    }
    if categories.is_empty() {
        return Vec::new();
    }
    let has_views = design
        .root
        .hint("cad", "views")
        .and_then(|v| match v {
            Value::List(items) => Some(!items.is_empty()),
            _ => None,
        })
        .unwrap_or(true);
    let mut excluded = BTreeSet::new();
    for key in ["open", "opens", "sections"] {
        if let Some(val) = design.root.hint("cad", key) {
            collect_excluded_names(val, &mut excluded);
        }
    }
    let mut out = Vec::new();
    for cat in categories {
        let all_excluded = !excluded.is_empty()
            && cat_names
                .iter()
                .filter(|(c, _)| *c == cat)
                .all(|(_, name)| excluded.contains(name));
        if !has_views || all_excluded {
            out.push(ContractFinding {
                kind: ContractKind::JointVisibility,
                severity: ContractSeverity::Error,
                part: design.root.path.clone(),
                message: format!(
                    "joint category `{cat}` is present in `{}` but not shown in any cut or view",
                    design.root.path
                ),
                fix: format!(
                    "expose at least one `{cat}` instance in `cad.views`, `cad.sections`, or `cad.open`"
                ),
                machine_fix: None,
            });
        }
    }
    out
}

fn is_hardware_token(raw: &str) -> bool {
    let t = terms();
    let s = raw.to_ascii_lowercase();
    if t.hardware_exclude
        .iter()
        .any(|bad| s.contains(bad.as_str()))
    {
        return false;
    }
    t.hardware_tokens.iter().any(|tok| {
        s == *tok || s.ends_with(&format!("_{tok}")) || s.starts_with(&format!("{tok}_"))
    })
}

fn is_uncut_hardware(node: &Node) -> bool {
    if node.cut || (node.solid && node.nodes.is_empty() && node.of == "block") {
        return false;
    }
    is_hardware_token(&node.name)
        || is_hardware_token(&node.of)
        || node.role.as_deref().is_some_and(is_hardware_token)
}

#[derive(Clone, Copy)]
enum WholeState {
    Plain,
    Whole,
}

fn collect_uncut_hardware(node: &Node, parent: WholeState, out: &mut Vec<ContractFinding>) {
    let is_whole = matches!(parent, WholeState::Whole)
        || node.hint("cad", "whole").and_then(Value::flag) == Some(true);
    let next = if is_whole {
        WholeState::Whole
    } else {
        WholeState::Plain
    };
    if !is_whole && is_uncut_hardware(node) {
        out.push(ContractFinding {
            kind: ContractKind::UncutHardware,
            severity: ContractSeverity::Error,
            part: node.path.clone(),
            message: format!(
                "hardware `{}` ({}) lacks `cad.whole = true` and would be hatched in sections",
                node.path, node.of
            ),
            fix: format!("add `cad = {{ whole = true }}` to `{}`", node.path),
            machine_fix: None,
        });
    }
    for child in &node.nodes {
        collect_uncut_hardware(child, next, out);
    }
}

#[must_use]
pub fn check_uncut_hardware(design: &Design) -> Vec<ContractFinding> {
    let mut out = Vec::new();
    collect_uncut_hardware(&design.root, WholeState::Plain, &mut out);
    out
}
