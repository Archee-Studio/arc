use std::collections::HashMap;
use std::hash::{BuildHasher, Hasher};

use arc_design::{Design, Node};

struct FxHasher(u64);

impl Hasher for FxHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        let mut h = self.0;
        for &b in bytes {
            h = (h.rotate_left(5) ^ u64::from(b)).wrapping_mul(0x517c_c1b7_2722_0a95);
        }
        self.0 = h;
    }
}

#[derive(Default)]
struct FxBuild;

impl BuildHasher for FxBuild {
    type Hasher = FxHasher;

    fn build_hasher(&self) -> Self::Hasher {
        FxHasher(0)
    }
}

#[derive(Default)]
pub(crate) struct Graph {
    joined_to: HashMap<String, Vec<String>>,
    touches: HashMap<String, Vec<String>>,
}

struct GraphArena<'a> {
    names: Vec<&'a str>,
    ids: HashMap<&'a str, usize, FxBuild>,
    touch_adj: Vec<Vec<usize>>,
}

impl<'a> GraphArena<'a> {
    fn intern(&mut self, name: &'a str) -> usize {
        if let Some(&id) = self.ids.get(name) {
            return id;
        }
        let id = self.names.len();
        self.names.push(name);
        self.ids.insert(name, id);
        self.touch_adj.push(Vec::new());
        id
    }

    fn strip_to_id(&self, candidate: &str) -> Option<usize> {
        let mut current = candidate;
        loop {
            if let Some(&id) = self.ids.get(current) {
                return Some(id);
            }
            let (head, _) = current.rsplit_once('.')?;
            current = head;
        }
    }

    fn resolve_id(&mut self, raw: &'a str, scope: &str, scratch: &mut String) -> Option<usize> {
        if raw.is_empty() {
            return None;
        }
        if let Some(id) = self.strip_to_id(raw) {
            return Some(id);
        }
        if !scope.is_empty() {
            scratch.clear();
            scratch.reserve(scope.len() + 1 + raw.len());
            scratch.push_str(scope);
            scratch.push('.');
            scratch.push_str(raw);
            if let Some(id) = self.strip_to_id(scratch.as_str()) {
                return Some(id);
            }
        }
        Some(self.intern(raw))
    }

    fn link(&mut self, a: usize, b: usize) {
        if a == b {
            return;
        }
        let a_empty = self.names.get(a).is_none_or(|s| s.is_empty());
        let b_empty = self.names.get(b).is_none_or(|s| s.is_empty());
        if a_empty || b_empty {
            return;
        }
        if let Some(adj) = self.touch_adj.get_mut(a) {
            adj.push(b);
        }
        if let Some(adj) = self.touch_adj.get_mut(b) {
            adj.push(a);
        }
    }

    fn sort_dedup_names(&self, ids: &mut Vec<usize>) -> Vec<String> {
        ids.sort_unstable_by(|&a, &b| {
            let sa = self.names.get(a).copied().unwrap_or("");
            let sb = self.names.get(b).copied().unwrap_or("");
            sa.cmp(sb).then_with(|| a.cmp(&b))
        });
        ids.dedup();
        ids.iter()
            .filter_map(|&id| self.names.get(id).map(|s| (*s).to_owned()))
            .collect()
    }
}

fn collect_tree<'a>(
    node: &'a Node,
    parent_id: usize,
    arena: &mut GraphArena<'a>,
    parents: &mut Vec<usize>,
    nodes: &mut Vec<(&'a Node, usize)>,
) {
    let id = arena.intern(node.path.as_str());
    if parents.len() <= id {
        parents.resize(id + 1, usize::MAX);
    }
    if let Some(slot) = parents.get_mut(id) {
        *slot = parent_id;
    }
    nodes.push((node, id));
    for child in &node.nodes {
        collect_tree(child, id, arena, parents, nodes);
    }
}

impl Graph {
    pub(crate) fn build(design: &Design) -> Self {
        let mut arena = GraphArena {
            names: Vec::new(),
            ids: HashMap::with_hasher(FxBuild),
            touch_adj: Vec::new(),
        };
        let mut parents = Vec::new();
        let mut nodes = Vec::new();
        collect_tree(
            &design.root,
            usize::MAX,
            &mut arena,
            &mut parents,
            &mut nodes,
        );

        let mut joined_to: HashMap<String, Vec<String>> = HashMap::new();
        let mut scratch = String::new();
        let mut host_ids = Vec::new();

        for (node, node_id) in nodes {
            let parent_id = parents.get(node_id).copied().unwrap_or(usize::MAX);
            let scope = if parent_id == usize::MAX {
                ""
            } else {
                arena.names.get(parent_id).copied().unwrap_or("")
            };
            host_ids.clear();
            if let Some(host) = node.host.as_deref()
                && let Some(resolved) = arena.resolve_id(host, scope, &mut scratch)
                && resolved != node_id
            {
                host_ids.push(resolved);
            }
            for raw in &node.seat.hosts {
                if let Some(resolved) = arena.resolve_id(raw.as_str(), scope, &mut scratch)
                    && resolved != node_id
                {
                    host_ids.push(resolved);
                }
            }
            if !host_ids.is_empty() {
                let names = arena.sort_dedup_names(&mut host_ids);
                for &hid in &host_ids {
                    arena.link(node_id, hid);
                }
                joined_to.insert(node.path.clone(), names);
            }
        }

        let mut resolved_ids = Vec::new();
        for group in &design.meets {
            resolved_ids.clear();
            for raw in group {
                if let Some(id) = arena.resolve_id(raw.as_str(), "", &mut scratch) {
                    resolved_ids.push(id);
                }
            }
            for (index, &a) in resolved_ids.iter().enumerate() {
                for &b in resolved_ids.iter().skip(index + 1) {
                    arena.link(a, b);
                }
            }
        }

        for (a, b) in &design.overlaps {
            if let (Some(left), Some(right)) = (
                arena.resolve_id(a.as_str(), "", &mut scratch),
                arena.resolve_id(b.as_str(), "", &mut scratch),
            ) {
                arena.link(left, right);
            }
        }

        let mut touches = HashMap::new();
        let mut empty = Vec::new();
        for id in 0..arena.touch_adj.len() {
            let mut adj = std::mem::take(arena.touch_adj.get_mut(id).unwrap_or(&mut empty));
            if adj.is_empty() {
                continue;
            }
            let neighbors = arena.sort_dedup_names(&mut adj);
            if let Some(&key) = arena.names.get(id) {
                touches.insert(key.to_owned(), neighbors);
            }
        }

        Self { joined_to, touches }
    }

    pub(crate) fn joined_to(&self, path: &str) -> &[String] {
        self.joined_to.get(path).map_or(&[], Vec::as_slice)
    }

    pub(crate) fn touches(&self, path: &str) -> &[String] {
        self.touches.get(path).map_or(&[], Vec::as_slice)
    }
}
