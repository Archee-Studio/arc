use crate::{place, tallied};
use arc_kernel::mesh::weigh;
use crate::lower::{Design, Node, Value};
use arc_kernel::solid::Body;

const DENSITY: [i16; 5] = [-18, 6, 0, 0, 0];

fn density(root: &Node, path: &str) -> Option<f64> {
    let rest = path.strip_prefix(root.path.as_str())?.split('#').next()?;
    let mut node = root;
    let mut found = own(root);
    for name in rest.split('.').filter(|name| !name.is_empty()) {
        let Some(next) = node.find(name) else { break };
        node = next;
        found = own(node).or(found);
    }
    found
}

fn own(node: &Node) -> Option<f64> {
    let given = node.fact("density").and_then(Value::number)?;
    (given.dims == DENSITY).then_some(given.base)
}

fn total(design: &Design, bodies: &[Body]) -> Option<f64> {
    let mut sum = 0.0;
    for body in bodies {
        sum += density(&design.root, &body.path)? * weigh(body).ok()?.volume;
    }
    Some(sum)
}

pub(crate) fn fill(design: &mut Design, bodies: &[Body]) {
    if place(design, "mass") {
        let mass = total(design, bodies);
        tallied(design, None, mass);
    }
}
