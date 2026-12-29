use crate::lower::{Design, Node, Value};
use arc_kernel::solid::Body;

use crate::layout::marks::{Base, Size, Written};

pub(crate) fn gaps(
    design: &Design,
    bodies: &[Body],
    only: Option<&[&str]>,
    written: &Written,
) -> Vec<Size> {
    let asked = only.is_some_and(|names| names.contains(&"across"));
    if only.is_some() && !asked {
        return Vec::new();
    }
    let root = &design.root;
    let within = |path: &str, node: &Node| {
        path.strip_prefix(node.path.as_str())
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(['.', '#']))
    };
    let carries = |node: &Node| {
        let hosts = root.nodes.iter().filter_map(|other| other.host.as_deref());
        hosts.into_iter().any(|host| within(host, node))
            || bodies
                .iter()
                .filter(|body| within(&body.path, node))
                .count()
                > 1
            || design.overlaps.iter().any(|(mover, _)| within(mover, node))
    };
    let mut out = Vec::new();
    for child in &root.nodes {
        let named = match child.hint("cad", "dims") {
            Some(Value::List(names)) => names.iter().any(|name| name.text() == Some("across")),
            _ => false,
        };
        if !(asked || named || (child.poses.len() == 1 && carries(child))) {
            continue;
        }
        let Some(pose) = child.poses.first() else {
            continue;
        };
        let Some(around) = crate::layout::marks::reach(child, pose) else {
            continue;
        };
        for shift in child.shifts.iter().filter(|shift| shift.name == "across") {
            let value = shift.size.base.abs();
            out.push(Size::Span {
                a: shift.from,
                b: shift.to,
                around,
                label: written.length(value),
                value,
                cut: false,
                base: Base::default(),
            });
        }
    }
    out
}
