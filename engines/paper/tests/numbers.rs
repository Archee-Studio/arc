use std::collections::BTreeMap;
use std::fs;

use arc_compiler::eval::{EvalConfig, EvaluatedPart, Value, eval_program};
use arc_paper::{Known, model};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../");
const KIT: &str = "std/kits/gearbox/";
const NEAR: f64 = 1e-9;

const NOT_NUMBERS: [&str; 3] = [".about", ".dossier.", ".mesh.section."];

type Facts = BTreeMap<String, Known>;

fn flat(path: &str, value: &Value, out: &mut Facts) {
    let known = match value {
        Value::Qty(size) => size_of(size.base, ""),
        Value::Fitted { size, hole, shaft } if shaft.is_empty() => size_of(size.base, hole),
        Value::Fitted { size, hole, shaft } => size_of(size.base, &format!("{hole}/{shaft}")),
        Value::Int(whole) => size_of(whole.to_string().parse().unwrap_or(f64::NAN), ""),
        Value::Rational { num, den } => {
            let part = |whole: String| whole.parse::<f64>().unwrap_or(f64::NAN);
            size_of(part(num.to_string()) / part(den.to_string()), "")
        }
        Value::Text(text) | Value::Variant(text) => Known::Text(text.clone()),
        Value::Bool(flag) => Known::Flag(*flag),
        Value::List(items) => {
            for (index, item) in items.iter().enumerate() {
                flat(&format!("{path}.{index}"), item, out);
            }
            return;
        }
        Value::PartInstance(part) => {
            walk(path, part, out);
            return;
        }
        Value::Interval(_) | Value::Range { .. } => return,
    };
    let _ = out.insert(path.to_owned(), known);
}

fn size_of(si: f64, fit: &str) -> Known {
    Known::Size {
        si,
        dims: [0; 5],
        fit: fit.to_owned(),
    }
}

fn walk(path: &str, part: &EvaluatedPart, out: &mut Facts) {
    if part.part_name == "cut" {
        let _ = out.insert(format!("{path}.cut"), Known::Flag(true));
        for body in part.fields.values() {
            flat(path, body, out);
        }
        return;
    }
    for (index, key) in ["name", "sign", "value"].iter().enumerate() {
        if part.part_name == "Row"
            && let Some(value) = part.fields.get(*key)
        {
            flat(&format!("{path}.{index}"), value, out);
        }
    }
    for (name, value) in &part.fields {
        flat(&format!("{path}.{name}"), value, out);
    }
}

fn same(old: &Known, new: &Known) -> bool {
    match (old, new) {
        (
            Known::Size {
                si: a, fit: held, ..
            },
            Known::Size { si: b, fit, .. },
        ) => (a - b).abs() <= NEAR * a.abs().max(1e-3) && held == fit,
        (Known::Text(a), Known::Text(b)) => a == b || b.get(1..) == Some(a),
        (a, b) => a == b,
    }
}

fn broken(part: &EvaluatedPart) -> Vec<String> {
    let own = part.invariants.iter().filter(|rule| !rule.passed);
    let own = own.map(|rule| format!("{}: {:?} does not hold", part.path, rule.message));
    own.chain(part.children.values().flat_map(broken)).collect()
}

fn differences(file: &str, part: &str, root: &str) -> Result<Vec<String>, String> {
    let beside = |name: &str| fs::read_to_string(format!("{ROOT}{KIT}{name}")).ok();
    let old = model(file, &beside).map_err(|err| err.to_string())?;
    let read = |path: &str| fs::read_to_string(format!("{ROOT}{path}")).ok();
    let config = EvalConfig {
        max_steps: 10_000_000,
        ..EvalConfig::default()
    };
    let new = eval_program(&format!("{KIT}{file}"), part, &[], &read, &config)
        .map_err(|err| err.to_string())?;
    let mut found = Facts::new();
    walk(root, &new, &mut found);
    let old = old.facts();
    if old.len() < 100 {
        return Err("the reference is empty".to_owned());
    }
    let rules = broken(&new);
    Ok(old
        .iter()
        .filter(|(path, _)| !NOT_NUMBERS.iter().any(|word| path.contains(word)))
        .filter_map(|(path, known)| match found.get(path) {
            Some(new) if same(known, new) => None,
            Some(new) => Some(format!("{path}: old {known:?}, new {new:?}")),
            None => Some(format!("{path}: old {known:?}, new has none")),
        })
        .chain(rules)
        .collect())
}

fn shown(file: &str, part: &str, root: &str) -> Result<String, String> {
    differences(file, part, root).map(|lines| lines.join("\n"))
}

#[test]
fn the_gear_has_the_same_numbers() {
    let left = shown("golden_gear.arcl", "GoldenGear", "golden_gear");
    assert!(
        left == Ok(String::new()),
        "{}",
        left.unwrap_or_else(|err| err)
    );
}

#[test]
fn the_gearbox_has_the_same_numbers() {
    let left = shown("golden.arcl", "Golden", "golden");
    assert!(
        left == Ok(String::new()),
        "{}",
        left.unwrap_or_else(|err| err)
    );
}
