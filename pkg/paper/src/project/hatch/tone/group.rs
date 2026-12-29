use std::collections::HashMap;

use crate::lower::{Node, Quantity, Value};
use arc_kernel::solid::Body;

pub(crate) fn pitch_rank(scale_i: usize) -> usize {
    match scale_i {
        1 => 0,
        0 => 1,
        _ => 2,
    }
}

fn node_at<'a>(root: &'a Node, path: &str) -> Option<&'a Node> {
    let rel = path.strip_prefix(root.path.as_str())?;
    if rel.is_empty() {
        return Some(root);
    }
    let mut node = root;
    for part in rel.strip_prefix('.')?.split('.') {
        let name = part.split('#').next().unwrap_or("");
        node = node.nodes.iter().find(|child| child.name == name)?;
    }
    Some(node)
}

fn ring_parent(root: &Node, body: &Body) -> Option<String> {
    let tag = body.path.split_once('#').map_or("", |(_, rest)| rest);
    for leaf in body.leaves.iter().filter(|leaf| !leaf.cut && !leaf.fill) {
        let Some(node) = node_at(root, &leaf.path) else {
            continue;
        };
        let role = node.hint("cad", "ring").and_then(Value::text);
        if matches!(role, Some("inner" | "outer")) {
            let clean = leaf.path.split('#').next().unwrap_or("");
            let (parent, _) = clean.rsplit_once('.')?;
            return Some(if tag.is_empty() {
                parent.to_owned()
            } else {
                format!("{parent}#{tag}")
            });
        }
    }
    None
}

pub(crate) fn body_rings(root: &Node, bodies: &[Body]) -> Vec<Option<usize>> {
    let mut ring_ids: HashMap<String, usize> = HashMap::new();
    bodies
        .iter()
        .map(|body| {
            let parent = ring_parent(root, body)?;
            let next_id = ring_ids.len();
            Some(*ring_ids.entry(parent).or_insert(next_id))
        })
        .collect()
}

fn length_fact(node: &Node, names: &[&str]) -> Option<f64> {
    let dims = Quantity::length(0.0).dims;
    names.iter().find_map(|name| {
        node.fact(name)
            .and_then(Value::number)
            .filter(|q| q.dims == dims && q.base.is_finite() && q.base > 0.0)
            .map(|q| q.base)
    })
}

fn node_gear_reach(node: &Node) -> Option<f64> {
    let module = length_fact(node, &["module", "m", "m_n", "m_e"]);
    let tip = length_fact(node, &["tip_d", "throat_d"]);
    let root = length_fact(node, &["root_d"]);
    let pitch = length_fact(node, &["pitch_d"]);
    let kind_gear = matches!(
        node.hint("cad", "kind").and_then(Value::text),
        Some("toothed" | "worm" | "worm wheel" | "bevel")
    );
    let is_gear = kind_gear
        || pitch.is_some()
        || (module.is_some() && (tip.is_some() || root.is_some() || node.fact("teeth").is_some()))
        || node.hint("cad", "teeth").is_some()
        || node.hint("cad", "bevel").is_some();
    if !is_gear {
        return None;
    }
    let radial = tip
        .zip(root)
        .map(|(t, r)| ((t - r) * 0.5).max(0.0))
        .unwrap_or(0.0);
    let from_mod = module.map_or(0.0, |m| m * 2.5);
    Some(radial.max(from_mod).clamp(8.0, 28.0))
}

fn leaf_gear_reach(root: &Node, leaf_path: &str) -> Option<f64> {
    let mut cur = leaf_path.split('#').next().unwrap_or("");
    for _ in 0..3 {
        if let Some(reach) = node_at(root, cur).and_then(node_gear_reach) {
            return Some(reach);
        }
        let Some((parent, _)) = cur.rsplit_once('.') else {
            break;
        };
        cur = parent;
    }
    None
}

pub(crate) fn body_gear_reach(root: &Node, bodies: &[Body]) -> Vec<f64> {
    bodies
        .iter()
        .map(|body| {
            body.leaves
                .iter()
                .filter(|leaf| !leaf.cut && !leaf.fill)
                .filter_map(|leaf| leaf_gear_reach(root, &leaf.path))
                .fold(0.0, f64::max)
        })
        .collect()
}

pub(crate) fn build_groups(
    bodies: &[usize],
    rings: &[Option<usize>],
) -> (Vec<usize>, Vec<Vec<usize>>, Vec<Option<usize>>) {
    let mut group_of: Vec<usize> = vec![0; bodies.len()];
    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut group_ring: Vec<Option<usize>> = Vec::new();
    let mut by_ring: HashMap<usize, usize> = HashMap::new();
    for (idx, body) in bodies.iter().enumerate() {
        let ring_id = rings.get(*body).copied().flatten();
        let gid = match ring_id.and_then(|rid| by_ring.get(&rid).copied()) {
            Some(existing) => {
                if let Some(bucket) = groups.get_mut(existing) {
                    bucket.push(idx);
                }
                existing
            }
            None => {
                let next = groups.len();
                groups.push(vec![idx]);
                group_ring.push(ring_id);
                if let Some(rid) = ring_id {
                    by_ring.insert(rid, next);
                }
                next
            }
        };
        if let Some(slot) = group_of.get_mut(idx) {
            *slot = gid;
        }
    }
    (group_of, groups, group_ring)
}

pub(crate) fn group_adjacency(
    adj: &[Vec<usize>],
    group_of: &[usize],
    groups: &[Vec<usize>],
) -> Vec<Vec<usize>> {
    let mut out: Vec<Vec<usize>> = vec![Vec::new(); groups.len()];
    for (gid, members) in groups.iter().enumerate() {
        let mut seen: Vec<usize> = Vec::new();
        for member in members {
            for neighbor in adj.get(*member).into_iter().flatten() {
                let Some(&ngid) = group_of.get(*neighbor) else {
                    continue;
                };
                if ngid != gid && !seen.contains(&ngid) {
                    seen.push(ngid);
                }
            }
        }
        if let Some(slot) = out.get_mut(gid) {
            *slot = seen;
        }
    }
    out
}
