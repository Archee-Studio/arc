use arc_design::{Design, Node, Value};

use crate::ask::note::{Note, note};

fn tooth_tokens(name: &str) -> Vec<u64> {
    let mut out = Vec::new();
    let bytes = name.as_bytes();
    let mut idx = 0;
    while idx < bytes.len() {
        let Some(&ch) = bytes.get(idx) else {
            break;
        };
        if !matches!(ch, b'z' | b'Z') {
            idx += 1;
            continue;
        }
        let prev_ok = idx
            .checked_sub(1)
            .and_then(|p| bytes.get(p))
            .is_none_or(|b| !b.is_ascii_alphanumeric() && *b != b'_');
        if !prev_ok {
            idx += 1;
            continue;
        }
        let start = idx + 1;
        let mut end = start;
        while bytes.get(end).is_some_and(u8::is_ascii_digit) {
            end += 1;
        }
        let next_ok = bytes
            .get(end)
            .is_none_or(|b| !b.is_ascii_alphanumeric() && *b != b'_');
        if end > start
            && next_ok
            && let Some(digits) = name.get(start..end)
            && let Ok(count) = digits.parse::<u64>()
        {
            out.push(count);
        }
        idx = end.max(idx + 1);
    }
    out
}

fn find_target<'a>(design: &'a Design, scope: &Node, wanted: &str) -> Option<&'a Node> {
    let scoped = format!("{}.{wanted}", scope.path);
    if let Some(found) = design.root.walk().find(|node| node.path == scoped) {
        return Some(found);
    }
    if let Some(found) = design.root.walk().find(|node| node.path == wanted) {
        return Some(found);
    }
    let suffix = format!(".{wanted}");
    design.root.walk().find(|node| node.path.ends_with(&suffix))
}

fn solved_teeth(node: &Node) -> Option<u64> {
    let num = node.fact("teeth").and_then(Value::number)?;
    if num.dims != [0; 5] || !num.base.is_finite() || num.base <= 0.0 {
        return None;
    }
    let rounded = num.base.round();
    if (num.base - rounded).abs() > 1e-6 {
        return None;
    }
    format!("{rounded:.0}").parse::<u64>().ok()
}

pub(crate) fn check(design: &Design) -> Vec<Note> {
    let mut out = Vec::new();
    for node in design.root.walk() {
        let Some(Value::List(sheets)) = node.hint("cad", "sheets") else {
            continue;
        };
        for entry in sheets {
            let Some(of) = entry.field("of").and_then(Value::text) else {
                continue;
            };
            let Some(name) = entry.field("name").and_then(Value::text) else {
                continue;
            };
            let tokens = tooth_tokens(name);
            if tokens.is_empty() {
                continue;
            }
            let Some(target) = find_target(design, node, of) else {
                continue;
            };
            let Some(teeth) = solved_teeth(target) else {
                continue;
            };
            for claimed in tokens {
                if claimed != teeth {
                    out.push(note(
                        design,
                        &target.path,
                        format!(
                            "cad.sheets name \"{name}\" says z{claimed}, but solved teeth = {teeth}"
                        ),
                        "update cad.sheets[].name to match the solved teeth count",
                    ));
                }
            }
        }
    }
    out
}

#[cfg(test)]
#[path = "teeth.test.rs"]
mod tests;
