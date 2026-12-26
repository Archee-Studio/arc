use std::collections::HashMap;

use arc_design::{Node, Value};
use arc_solid::Body;

pub(super) fn pitch_rank(scale_i: usize) -> usize {
    match scale_i {
        1 => 0,
        0 => 1,
        _ => 2,
    }
}

pub(super) fn push_unique_row(dst: &mut Vec<[f64; 4]>, row: [f64; 4]) {
    if !dst
        .iter()
        .any(|seen| seen.iter().zip(&row).all(|(a, b)| (*a - *b).abs() < 1e-6))
    {
        dst.push(row);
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

pub(super) fn body_rings(root: &Node, bodies: &[Body]) -> Vec<Option<usize>> {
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

pub(super) fn build_groups(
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

pub(super) fn group_adjacency(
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
