use arc_kernel::solid::{Body, Box3};

use crate::lower::paper::{NEW, ROUTE, cad, put};
use crate::lower::{Node, Quantity, Value};
use crate::project::view::detail::{lost, spot};

fn place(x: f64, y: f64) -> Value {
    let size = |value| Value::Number(Quantity::length(value));
    Value::List(vec![size(x), size(y)])
}

fn stepped(node: &Node, names: &[Value]) -> Result<Value, String> {
    let mut boxes = names
        .iter()
        .filter_map(Value::text)
        .map(|name| {
            spot(node, name).ok_or_else(|| {
                format!(
                    "{}.paper cuts through `{name}`, which is not here; {}",
                    node.path,
                    lost(node, name)
                )
            })
        })
        .collect::<Result<Vec<Box3>, String>>()?;
    boxes.sort_by(|a, b| a.middle().x.total_cmp(&b.middle().x));
    let mut out = Vec::new();
    let mut from = boxes.first().map_or(0.0, |one| one.low.x);
    for (index, one) in boxes.iter().enumerate() {
        let to = boxes.get(index + 1).map_or(one.high.x, |next| {
            f64::midpoint(one.high.x.max(one.middle().x), next.low.x.min(next.middle().x))
        });
        if to <= from {
            return Err(format!(
                "{}.paper cuts through parts that stand behind each other from the front; name parts that stand side by side",
                node.path
            ));
        }
        out.extend([place(from, one.middle().y), place(to, one.middle().y)]);
        from = to;
    }
    Ok(Value::List(out))
}

pub(crate) fn settle(node: &mut Node, bodies: &[Body]) -> Result<(), String> {
    for child in &mut node.nodes {
        settle(child, bodies)?;
    }
    if node.hint("cad", NEW).is_none() {
        return Ok(());
    }
    let route = match node.hint("cad", ROUTE) {
        Some(Value::List(names)) => Some(stepped(node, names)?),
        _ => None,
    };
    let head = format!("{}.", node.path);
    let many = bodies.iter().filter(|body| body.path.starts_with(&head)).count() > 1;
    cad(node, |fields| {
        fields.retain(|(name, _)| name != NEW && name != ROUTE);
        if let Some(route) = route {
            put(fields, "section_path", route);
        }
        if many {
            put(fields, "hidden", Value::Flag(false));
            put(fields, "mend", Value::Flag(false));
        }
    });
    Ok(())
}
