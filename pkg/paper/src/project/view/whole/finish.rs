use crate::lower::{Node, Quantity, Value};

pub(crate) use crate::layout::rules::limit::limits;
use crate::layout::signs::surface;
use crate::project::view::whole::add;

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

fn walk(node: &Node, path: &str, out: &mut Vec<Value>) {
    for (face, hole, size) in faces(node) {
        let Some(ra) = ra((hole, size)) else { continue };
        let face = if path.is_empty() {
            face.to_owned()
        } else {
            format!("{path}.{face}")
        };
        out.push(Value::Record(vec![
            ("ra".to_owned(), Value::Number(Quantity::plain(ra))),
            ("machined".to_owned(), Value::Flag(true)),
            ("face".to_owned(), Value::Text(face)),
        ]));
    }
    for child in node.nodes.iter().filter(|child| !child.poses.is_empty()) {
        let path = if path.is_empty() {
            child.name.clone()
        } else {
            format!("{path}.{}", child.name)
        };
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

pub(crate) fn mark(root: &mut Node) {
    if root.walk().any(marked) {
        return;
    }
    let mut found = Vec::new();
    walk(root, "", &mut found);
    add(root, "marks", found);
}
