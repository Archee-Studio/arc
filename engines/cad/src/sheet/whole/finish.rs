use arc_design::{Node, Quantity, Value};
use arc_solid::Shape;

use super::add;
use crate::limit::limits;
use crate::signs::surface;

const SHARE: f64 = 0.05;
const SERIES: [f64; 8] = [0.1, 0.2, 0.4, 0.8, 1.6, 3.2, 6.3, 12.5];

fn ra((hole, size): (bool, &Quantity)) -> Option<f64> {
    let fit = size.fit.as_deref()?;
    let (first, last) = fit.split_once('/').unwrap_or((fit, fit));
    let (upper, lower) = limits(size.base, if hole { first } else { last })?;
    let wanted = SHARE * (upper - lower);
    let off = |value: &f64| (value / wanted).ln().abs();
    SERIES
        .into_iter()
        .min_by(|a, b| off(a).total_cmp(&off(b)))
        .filter(|_| wanted > 0.0)
}

fn faces(node: &Node) -> Vec<(&'static str, bool, &Quantity)> {
    let size = |name: &str| node.fact(name).and_then(Value::number);
    let found = match (node.of.as_str(), node.cut) {
        ("cylinder", cut) => vec![("side", cut, size("d"))],
        ("tube", false) => vec![("side", false, size("d")), ("bore", true, size("bore"))],
        _ => Vec::new(),
    };
    let sized = |(face, hole, size): (_, _, Option<_>)| size.map(|size| (face, hole, size));
    found.into_iter().filter_map(sized).collect()
}

fn lined(parent: &Node, node: &Node) -> Option<Quantity> {
    let mut bore = parent.fact("bore").and_then(Value::number)?.clone();
    let shape = &node.pieces.first().filter(|_| !node.cut)?.shape;
    let Shape::Turn { outline, .. } = shape else {
        return None;
    };
    let (low, _) = outline.bounds();
    if node.of != "revolve" || low.1 <= 1e-6 || (bore.base / 2.0 - low.1).abs() > 1e-6 {
        return None;
    }
    let class = parent.fact("bore_fit").and_then(Value::text);
    bore.fit = bore.fit.or_else(|| class.map(Into::into));
    Some(bore)
}

fn finished(ra: f64, face: String) -> Value {
    Value::Record(vec![
        ("ra".to_owned(), Value::Number(Quantity::plain(ra))),
        ("machined".to_owned(), Value::Flag(true)),
        ("face".to_owned(), Value::Text(face)),
    ])
}

fn walk(node: &Node, path: &str, out: &mut Vec<Value>) {
    for (face, hole, size) in faces(node) {
        let Some(ra) = ra((hole, size)) else { continue };
        let face = if path.is_empty() {
            face.to_owned()
        } else {
            format!("{path}.{face}")
        };
        out.push(finished(ra, face));
    }
    for child in node.nodes.iter().filter(|child| !child.poses.is_empty()) {
        let path = if path.is_empty() {
            child.name.clone()
        } else {
            format!("{path}.{}", child.name)
        };
        if let Some(ra) = lined(node, child).and_then(|bore| ra((true, &bore))) {
            out.push(finished(ra, format!("{path}.bore")));
        }
        walk(child, &path, out);
    }
}

fn marked(node: &Node) -> bool {
    let finish = |mark: &Value| surface(&|name| mark.field(name).cloned()).is_some();
    match node.hint("cad", "marks") {
        Some(Value::List(marks)) => marks.iter().any(finish),
        Some(mark) => finish(mark),
        None => false,
    }
}

pub(super) fn mark(root: &mut Node) {
    if root.walk().any(marked) {
        return;
    }
    let mut found = Vec::new();
    walk(root, "", &mut found);
    add(root, "marks", found);
}

#[cfg(test)]
#[path = "finish.test.rs"]
mod tests;
