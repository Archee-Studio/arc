use std::collections::{BTreeMap, BTreeSet};

use arc_kernel::solid::{Body, Leaf};

use super::Node;

const DEEPEST: usize = 64;

fn known<'a>(root: &'a Node, path: &str) -> Option<&'a Node> {
    let rest = path.strip_prefix(root.path.as_str())?;
    let names = rest.split('.').filter(|name| !name.is_empty());
    Some(names.fold((root, true), |(node, open), name| {
        let next = node.nodes.iter().find(|child| open && child.name == name);
        next.map_or((node, false), |next| (next, true))
    }).0)
}

fn first<'a>(root: &'a Node, cut: &'a Node) -> &'a Node {
    let mut at = cut;
    for _ in 0..DEEPEST {
        let host = at.host.as_deref().and_then(|host| known(root, host));
        match host.filter(|host| host.cut) {
            Some(host) => at = host,
            None => break,
        }
    }
    at
}

fn stands_in<'a>(root: &'a Node, path: &str) -> BTreeSet<&'a str> {
    let mut out = BTreeSet::new();
    let mut at = known(root, path);
    for _ in 0..DEEPEST {
        let Some(node) = at else { break };
        let node = if node.cut {
            let room = first(root, node);
            let _ = out.insert(room.path.as_str());
            room
        } else {
            node
        };
        at = match (&node.host, node.path.rsplit_once('.')) {
            (Some(host), _) => known(root, host),
            (None, Some((whole, _))) => known(root, whole),
            (None, None) => None,
        };
    }
    out
}

pub(super) fn spare(root: &Node, body: &mut Body) {
    if !body.leaves.iter().any(|leaf| leaf.cut) {
        return;
    }
    let mut rooms: BTreeMap<&str, Vec<Leaf>> = BTreeMap::new();
    let mut stands: BTreeMap<String, BTreeSet<&str>> = BTreeMap::new();
    for leaf in body.leaves.iter().filter(|leaf| !leaf.cut) {
        let rows = stands
            .entry(leaf.path.clone())
            .or_insert_with(|| stands_in(root, &leaf.path));
        for room in rows.iter() {
            rooms.entry(room).or_default().push(leaf.clone());
        }
    }
    for leaf in body.leaves.iter_mut().filter(|leaf| leaf.cut) {
        let room = known(root, &leaf.path).filter(|node| node.cut);
        let kept = room.and_then(|node| rooms.get(first(root, node).path.as_str()));
        if let Some(kept) = kept {
            leaf.spare(kept);
        }
    }
}
