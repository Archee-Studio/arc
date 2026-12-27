use arc_design::{Node, Value};

const MAX_DEPTH: usize = 16;

pub(crate) const CAD_SHEET_KEYS: [&str; 51] = [
    "standard",
    "defaults",
    "layers",
    "font",
    "views",
    "sections",
    "scale",
    "turn",
    "hidden",
    "dims",
    "sheet",
    "frame",
    "title",
    "tables",
    "notes",
    "parts",
    "limits",
    "details",
    "aux",
    "projection",
    "section_path",
    "open",
    "opens",
    "medium",
    "oil",
    "language",
    "corner",
    "heading",
    "short",
    "roughness",
    "general",
    "edges",
    "half",
    "style",
    "auto",
    "centres",
    "numbers",
    "together",
    "shafts",
    "requirements",
    "sheets",
    "heat",
    "accuracy",
    "teeth",
    "shaded",
    "thru",
    "zones",
    "tolerance_table",
    "iso2768",
    "phantom",
    "margins",
];

const MARKS: [&str; 8] = [
    "length", "ordinate", "radius", "diameter", "pitch", "angle", "arc", "leader",
];

const EXTRA_SHEET_KEYS: [&str; 2] = ["units", "finish"];

pub(crate) fn is_sheet_key(name: &str) -> bool {
    CAD_SHEET_KEYS.contains(&name) || EXTRA_SHEET_KEYS.contains(&name)
}

fn has_geometry(node: &Node) -> bool {
    if node.cut {
        return false;
    }
    node.pieces.iter().any(|piece| !piece.cut)
        || node
            .rounds
            .iter()
            .any(|round| round.pieces.iter().any(|piece| !piece.cut))
        || node.nodes.iter().any(has_geometry)
}

fn direct_child(node: &Node) -> Option<&Node> {
    if node.solid || node.cut || !node.pieces.is_empty() || !node.rounds.is_empty() {
        return None;
    }
    let mut geom = node.nodes.iter().filter(|child| has_geometry(child));
    let child = geom.next()?;
    if geom.next().is_some() {
        return None;
    }
    if child.solid || child.cut || child.poses.len() != 1 {
        return None;
    }
    Some(child)
}

pub(crate) fn wrapper_chain(root: &Node) -> Vec<&Node> {
    let mut out = Vec::new();
    let mut cur = root;
    for _ in 0..MAX_DEPTH {
        let Some(next) = direct_child(cur) else {
            break;
        };
        out.push(next);
        cur = next;
    }
    out
}

#[cfg(test)]
pub(crate) fn effective_sheet_node(root: &Node) -> Option<&Node> {
    wrapper_chain(root).last().copied()
}

pub(crate) fn sheet_hint<'a>(root: &'a Node, name: &str) -> Option<&'a Value> {
    if let Some(value) = root.hint("cad", name) {
        return Some(value);
    }
    if !is_sheet_key(name) {
        return None;
    }
    wrapper_chain(root)
        .into_iter()
        .find_map(|child| child.hint("cad", name))
}

fn relative_prefix<'a>(root: &Node, child: &'a Node) -> Option<&'a str> {
    child
        .path
        .strip_prefix(root.path.as_str())?
        .strip_prefix('.')
}

fn prefix_path(child: &Node, prefix: &str, raw: &str) -> String {
    let Some(first) = raw.split('.').next() else {
        return raw.to_owned();
    };
    let base = first.split('#').next().unwrap_or(first);
    if base.is_empty() || child.find(base).is_none() {
        return raw.to_owned();
    }
    format!("{prefix}.{raw}")
}

fn rewrite_path_value(child: &Node, prefix: &str, value: &Value) -> Value {
    match value {
        Value::Text(raw) => Value::Text(prefix_path(child, prefix, raw)),
        Value::List(items) => Value::List(
            items
                .iter()
                .map(|item| rewrite_path_value(child, prefix, item))
                .collect(),
        ),
        other => other.clone(),
    }
}

fn rewrite_entry(name: &str, child: &Node, prefix: &str, value: &Value) -> Value {
    match (name, value) {
        ("open" | "aux", Value::Text(raw)) => Value::Text(prefix_path(child, prefix, raw)),
        (
            "medium" | "oil" | "details" | "sheets" | "open" | "aux" | "dims",
            Value::Record(fields),
        ) => {
            let rewritten = fields
                .iter()
                .map(|(key, val)| {
                    let is_path = matches!(
                        (name, key.as_str()),
                        ("medium" | "oil" | "details" | "sheets" | "aux", "of")
                            | ("sheets", "part")
                            | ("open", "of" | "exclude" | "slice")
                            | ("dims", "of" | "from" | "to" | "hide")
                    );
                    let next = if is_path {
                        rewrite_path_value(child, prefix, val)
                    } else {
                        val.clone()
                    };
                    (key.clone(), next)
                })
                .collect();
            Value::Record(rewritten)
        }
        _ => value.clone(),
    }
}

fn marks(value: &Value) -> bool {
    MARKS.iter().any(|name| value.field(name).is_some())
}

fn rewrite_value(name: &str, child: &Node, prefix: &str, value: &Value) -> Value {
    match name {
        "medium" | "oil" | "details" | "sheets" | "open" | "aux" | "dims" => match value {
            Value::List(items) => Value::List(
                items
                    .iter()
                    .map(|item| rewrite_entry(name, child, prefix, item))
                    .collect(),
            ),
            other => rewrite_entry(name, child, prefix, other),
        },
        _ => value.clone(),
    }
}

fn ruled(value: &Value) -> Option<Value> {
    let Value::List(items) = value else {
        return Some(value.clone());
    };
    let kept: Vec<Value> = items.iter().filter(|item| !marks(item)).cloned().collect();
    (!kept.is_empty() || items.is_empty()).then_some(Value::List(kept))
}

pub(crate) fn merge_sheet_cad(root: &Node) -> Option<Value> {
    let chain = wrapper_chain(root);
    if chain.is_empty() {
        return None;
    }
    let mut merged: Vec<(String, Value)> = match root.fact("cad") {
        Some(Value::Record(fields)) => fields.clone(),
        Some(_) => return None,
        None => Vec::new(),
    };
    let mut changed = false;
    let has_key = |fields: &[(String, Value)], key: &str| fields.iter().any(|(k, _)| k == key);
    for child in chain {
        let Some(Value::Record(fields)) = child.fact("cad") else {
            continue;
        };
        let prefix = relative_prefix(root, child);
        for (key, value) in fields {
            if !CAD_SHEET_KEYS.contains(&key.as_str()) {
                continue;
            }
            if has_key(&merged, key) {
                continue;
            }
            if (key == "oil" && has_key(&merged, "medium"))
                || (key == "medium" && has_key(&merged, "oil"))
            {
                continue;
            }
            let value = if key == "dims" {
                ruled(value)
            } else {
                Some(value.clone())
            };
            let Some(value) = value else { continue };
            let copied = match prefix {
                Some(prefix) => rewrite_value(key, child, prefix, &value),
                None => value,
            };
            merged.push((key.clone(), copied));
            changed = true;
        }
    }
    changed.then_some(Value::Record(merged))
}

#[cfg(test)]
#[path = "wrap.test.rs"]
mod tests;
