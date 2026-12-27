use arc_design::{Node, Value};
use arc_solid::{Body, Box3, V3};

use super::owed::{Gap, Lack};
use crate::signs::surface;

const MOVING: &str = include_str!("../../../data/moving.tsv");
const MIN_ENCLOSED_BODIES: usize = 6;
const MIN_OUTER_RATIO: f64 = 2.0;
const EPS: f64 = 1e-6;

fn has_fit(node: &Node) -> bool {
    node.facts.iter().any(|fact| {
        matches!(fact.name.as_str(), "d" | "bore")
            && fact.value.number().is_some_and(|qty| qty.fit.is_some())
    })
}

fn has_key_slot(node: &Node) -> bool {
    node.hint("cad", "tolerances")
        .and_then(|tol| tol.field("width"))
        .and_then(Value::text)
        .is_some()
}

pub(super) fn fitted_or_slotted(root: &Node) -> bool {
    root.walk().any(|node| has_fit(node) || has_key_slot(node))
}

fn encloses(outer: Box3, point: V3) -> bool {
    point.x >= outer.low.x
        && point.x <= outer.high.x
        && point.y >= outer.low.y
        && point.y <= outer.high.y
        && point.z >= outer.low.z
        && point.z <= outer.high.z
}

fn volume(bounds: Box3) -> f64 {
    let size = bounds.size();
    size.x.max(0.0) * size.y.max(0.0) * size.z.max(0.0)
}

fn has_cut_cavity(body: &Body) -> bool {
    body.leaves.iter().any(|leaf| leaf.cut)
}

fn is_enclosed(bodies: &[Body]) -> bool {
    if bodies.len() < MIN_ENCLOSED_BODIES {
        return false;
    }
    bodies.iter().enumerate().any(|(idx, outer)| {
        if !has_cut_cavity(outer) {
            return false;
        }
        let Some(outer_box) = outer.bounds() else {
            return false;
        };
        let outer_vol = volume(outer_box);
        if outer_vol <= EPS {
            return false;
        }
        bodies.iter().enumerate().any(|(other_idx, inner)| {
            if other_idx == idx {
                return false;
            }
            let Some(inner_box) = inner.bounds() else {
                return false;
            };
            encloses(outer_box, inner_box.middle())
                && outer_vol > MIN_OUTER_RATIO * volume(inner_box)
        })
    })
}

fn has_section_view(root: &Node) -> Option<bool> {
    let views = crate::wrap::sheet_hint(root, "views")?;
    let names: Vec<&str> = match views {
        Value::List(items) => items.iter().filter_map(Value::text).collect(),
        Value::Text(one) => vec![one.as_str()],
        _ => return None,
    };
    if names.is_empty() {
        return None;
    }
    Some(
        names
            .iter()
            .any(|name| name.starts_with("section") || *name == "half"),
    )
}

fn open_targets(root: &Node) -> (Vec<&str>, bool) {
    let Some(value) = crate::wrap::sheet_hint(root, "open") else {
        return (Vec::new(), false);
    };
    let entries: &[Value] = match value {
        Value::Flag(false) => return (Vec::new(), false),
        Value::List(items) => items.as_slice(),
        other => std::slice::from_ref(other),
    };
    let mut targets = Vec::new();
    let mut has_poly = false;
    for entry in entries {
        if entry.flag() == Some(false) {
            continue;
        }
        if let Some(of) = entry.field("of").and_then(Value::text) {
            targets.push(of);
        }
        if entry.field("points").is_some() || entry.field("polygon").is_some() {
            has_poly = true;
        }
    }
    (targets, has_poly)
}

fn target_covers(target: &str, path: &str) -> bool {
    let clean = path.split('#').next().unwrap_or(path);
    let tail = clean.split_once('.').map_or(clean, |(_, rest)| rest);
    tail == target
        || clean == target
        || tail.starts_with(&format!("{target}."))
        || target.starts_with(&format!("{tail}."))
        || clean.ends_with(&format!(".{target}"))
}

fn is_mechanism_subassembly(root: &Node, body: &Body) -> bool {
    let clean = body.path.split('#').next().unwrap_or(&body.path);
    let local = clean
        .strip_prefix(root.path.as_str())
        .map_or(clean, |rest| rest.trim_start_matches('.'));
    if let Some(node) = root.find(local) {
        if node.hint("cad", "ring").is_some() {
            return true;
        }
        if node
            .hint("cad", "kind")
            .and_then(Value::text)
            .is_some_and(|kind| moving("kind").any(|word| word == kind))
        {
            return true;
        }
    }
    let lower = local.to_lowercase();
    moving("name").any(|word| lower.contains(word))
}

fn moving(read: &str) -> impl Iterator<Item = &'static str> {
    MOVING
        .lines()
        .filter_map(|row| row.split_once('\t'))
        .filter_map(move |(how, word)| (how == read).then_some(word))
}

fn uncovered_mechanisms(root: &Node, bodies: &[Body], targets: &[&str]) -> Vec<String> {
    let Some(outer_box) = bodies
        .iter()
        .filter(|body| has_cut_cavity(body))
        .filter_map(Body::bounds)
        .max_by(|a, b| volume(*a).total_cmp(&volume(*b)))
    else {
        return Vec::new();
    };
    let outer_vol = volume(outer_box);
    if outer_vol <= EPS {
        return Vec::new();
    }
    let mut missing = Vec::new();
    for body in bodies {
        if !is_mechanism_subassembly(root, body) {
            continue;
        }
        let Some(inner_box) = body.bounds() else {
            continue;
        };
        if !encloses(outer_box, inner_box.middle())
            || outer_vol <= MIN_OUTER_RATIO * volume(inner_box)
        {
            continue;
        }
        if targets
            .iter()
            .any(|target| target_covers(target, &body.path))
        {
            continue;
        }
        let clean = body.path.split('#').next().unwrap_or(&body.path).to_owned();
        if !missing.contains(&clean) {
            missing.push(clean);
        }
    }
    missing
}

fn opaque_assembly_gap(root: &Node, bodies: &[Body]) -> Option<Gap> {
    if !is_enclosed(bodies) {
        return None;
    }
    let Some(false) = has_section_view(root) else {
        return None;
    };
    let (targets, has_poly) = open_targets(root);
    let has_open = match crate::wrap::sheet_hint(root, "open") {
        None | Some(Value::Flag(false)) => false,
        Some(Value::List(items)) => !items.is_empty(),
        Some(_) => true,
    };
    if !has_open {
        return Some(Gap::new(
            Lack::Note,
            "opaque assembly elevation hides internal components",
            "add a \"section\" view or cad.open = [{ of = \"...\", view = \"front\", ... }] to expose internal seats, seals, and joints",
        ));
    }
    if has_poly {
        return None;
    }
    let missing = uncovered_mechanisms(root, bodies, &targets);
    if missing.is_empty() {
        return None;
    }
    let sample = missing
        .iter()
        .take(3)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    Some(Gap::new(
        Lack::Note,
        format!("opaque assembly elevation leaves enclosed subassemblies hidden: {sample}"),
        format!("add a \"section\" view or extend cad.open to cover {sample}"),
    ))
}

fn medium_targets(root: &Node) -> Vec<&str> {
    let mut out = Vec::new();
    for key in ["medium", "oil"] {
        let Some(value) = crate::wrap::sheet_hint(root, key) else {
            continue;
        };
        let entries: &[Value] = match value {
            Value::Flag(false) => continue,
            Value::List(items) => items.as_slice(),
            other => std::slice::from_ref(other),
        };
        for entry in entries {
            if entry.flag() == Some(false) {
                continue;
            }
            if let Some(of) = entry.field("of").and_then(Value::text) {
                out.push(of);
            }
        }
    }
    out
}

pub(super) fn medium_hidden_gap(root: &Node) -> Option<Gap> {
    let media = medium_targets(root);
    if media.is_empty() {
        return None;
    }
    let Some(false) = has_section_view(root) else {
        return None;
    };
    let (opens, has_poly) = open_targets(root);
    if has_poly {
        return None;
    }
    let hidden = media
        .into_iter()
        .find(|cavity| !opens.iter().any(|target| target_covers(target, cavity)))?;
    Some(Gap::new(
        Lack::Oil,
        format!("declared cad.medium cavity `{hidden}` is hidden behind closed views"),
        format!(
            "add a \"section\" view or cad.open = [{{ of = \"{hidden}\", view = \"front\" }}] to expose the cavity"
        ),
    ))
}

fn has_slant(node: &Node) -> bool {
    node.walk().any(|one| {
        one.hint("cad", "slant")
            .and_then(Value::number)
            .is_some_and(|qty| qty.base.abs() > EPS)
    })
}

fn missing_slant_gap(root: &Node) -> Option<Gap> {
    root.walk().find_map(|node| {
        let helix = node.fact("helix").and_then(Value::number)?;
        if helix.angle().is_none() || helix.base.abs() <= EPS || has_slant(node) {
            return None;
        }
        let deg = helix.base.to_degrees();
        Some(Gap::new(
            Lack::Mark,
            format!(
                "angled/helical part `{}` omits tooth slant symbol",
                node.path
            ),
            format!("add slant = {deg:.1} deg inside cad = {{ ... }}"),
        ))
    })
}

fn has_datum_or_finish_mark(root: &Node) -> bool {
    root.walk().any(|node| {
        let has_mark = |mark: &Value| {
            mark.field("datum").and_then(Value::text).is_some()
                || surface(&|name| mark.field(name).cloned()).is_some()
        };
        match node.hint("cad", "marks") {
            Some(Value::List(items)) => items.iter().any(has_mark),
            Some(one) => has_mark(one),
            None => false,
        }
    })
}

fn missing_detail_marks_gap(root: &Node, bodies: &[Body]) -> Option<Gap> {
    if bodies.len() != 1 || !fitted_or_slotted(root) {
        return None;
    }
    if crate::wrap::sheet_hint(root, "roughness").is_none() || has_datum_or_finish_mark(root) {
        return None;
    }
    Some(Gap::new(
        Lack::Mark,
        "fitted or slotted detail sheet omits datum and surface marks",
        "add roughness = \"Ra 6.3\" (and bore Ra/datum) inside cad = { ... }",
    ))
}

fn has_dims_disabled(root: &Node) -> bool {
    crate::wrap::sheet_hint(root, "dims").and_then(Value::flag) == Some(false)
}

fn has_sized_parts(root: &Node, bodies: &[Body]) -> bool {
    bodies.len() > 1
        || fitted_or_slotted(root)
        || root.nodes.iter().any(|child| !child.facts.is_empty())
}

fn dims_suppressed_gap(root: &Node, bodies: &[Body]) -> Option<Gap> {
    if !has_dims_disabled(root) || !has_sized_parts(root, bodies) {
        return None;
    }
    Some(Gap::new(
        Lack::Wrong,
        "dims = false suppresses all drawing dimensions",
        "remove dims = false or use dims = [{ hide = \"across\" }]",
    ))
}

fn meets(a: Box3, b: Box3) -> bool {
    a.low.x < b.high.x - EPS
        && a.high.x > b.low.x + EPS
        && a.low.y < b.high.y - EPS
        && a.high.y > b.low.y + EPS
        && a.low.z < b.high.z - EPS
        && a.high.z > b.low.z + EPS
}

fn idle_cut_gap(bodies: &[Body]) -> Option<Gap> {
    let idle: Vec<&str> = bodies
        .iter()
        .flat_map(|body| {
            let solid: Vec<Box3> = body
                .leaves
                .iter()
                .filter(|leaf| !leaf.cut)
                .map(|leaf| leaf.bounds)
                .collect();
            let lone = |leaf: &&arc_solid::Leaf| {
                leaf.cut && !solid.is_empty() && !solid.iter().any(|b| meets(*b, leaf.bounds))
            };
            body.leaves
                .iter()
                .filter(lone)
                .map(|leaf| leaf.path.as_str())
                .collect::<Vec<_>>()
        })
        .collect();
    if idle.is_empty() {
        return None;
    }
    Some(Gap::new(
        Lack::Wrong,
        format!(
            "{} cuts nothing: it lies outside the material",
            idle.join(", ")
        ),
        "join the cut `in` the face it should sink into; `on` stands it outside",
    ))
}

pub(super) fn checks(root: &Node, bodies: &[Body]) -> Vec<Gap> {
    let mut out = Vec::new();
    if let Some(gap) = idle_cut_gap(bodies) {
        out.push(gap);
    }
    if let Some(gap) = dims_suppressed_gap(root, bodies) {
        out.push(gap);
    }
    if let Some(gap) = opaque_assembly_gap(root, bodies) {
        out.push(gap);
    }
    if let Some(gap) = medium_hidden_gap(root) {
        out.push(gap);
    }
    if let Some(gap) = missing_slant_gap(root) {
        out.push(gap);
    }
    if let Some(gap) = missing_detail_marks_gap(root, bodies) {
        out.push(gap);
    }
    out
}

#[cfg(test)]
#[path = "audit.test.rs"]
mod tests;
