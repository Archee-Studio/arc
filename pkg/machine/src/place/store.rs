use std::collections::BTreeMap;

use crate::model::{Fact, Join, Node, Piece, Seat};
use crate::value::Value;
use arc_kernel::solid::{FeatureKind, Pose};


#[derive(Clone, Debug)]
pub(super) struct RawPiece {
    pub(super) shape: arc_kernel::solid::Shape,
    pub(super) pose: Pose,
    pub(super) hollow: bool,
    pub(super) trims: Vec<arc_kernel::solid::Trim>,
    pub(super) kind: FeatureKind,
    pub(super) edge_kinds: Vec<FeatureKind>,
}

#[derive(Clone, Debug)]
pub(super) struct Entry {
    pub(super) name: String,
    pub(super) path: String,
    pub(super) of: String,
    pub(super) solid: bool,
    pub(super) cut: bool,
    pub(super) fused: bool,
    pub(super) facts: Vec<Fact>,
    pub(super) pieces: Vec<Piece>,
    pub(super) piece_kinds: Vec<FeatureKind>,
    pub(super) piece_edge_kinds: Vec<Vec<FeatureKind>>,
    pub(super) home: Option<usize>,
    pub(super) children: Vec<usize>,
    pub(super) joins: Vec<Join>,
    pub(super) exports: Vec<(String, String)>,
    pub(super) gone: Vec<String>,
}

impl Entry {
    pub(super) fn fact(&self, name: &str) -> Option<&Value> {
        self.facts
            .iter()
            .find(|fact| fact.name == name)
            .map(|fact| &fact.value)
    }

    pub(super) fn raws(&self) -> Vec<RawPiece> {
        self.pieces
            .iter()
            .enumerate()
            .map(|(index, piece)| RawPiece {
                shape: piece.shape.clone(),
                pose: piece.pose,
                hollow: self.cut != piece.cut,
                trims: piece.trims.clone(),
                kind: self
                    .piece_kinds
                    .get(index)
                    .copied()
                    .unwrap_or(FeatureKind::Plain),
                edge_kinds: self
                    .piece_edge_kinds
                    .get(index)
                    .cloned()
                    .unwrap_or_default(),
            })
            .collect()
    }

    pub(super) fn face_node(&self) -> Node {
        Node {
            name: self.name.clone(),
            path: self.path.clone(),
            of: self.of.clone(),
            solid: self.solid,
            cut: self.cut,
            fused: self.fused,
            facts: self.facts.clone(),
            poses: vec![Pose::default()],
            pieces: Vec::new(),
            piece_kinds: Vec::new(),
            piece_edge_kinds: Vec::new(),
            host: None,
            seat: Seat::default(),
            sunk: None,
            loose: false,
            shifts: Vec::new(),
            evens: Vec::new(),
            rounds: Vec::new(),
            rests: Vec::new(),
            role: None,
            topo_id: None,
            paper: None,
            gone: Vec::new(),
            per: None,
            joins: Vec::new(),
            nodes: Vec::new(),
        }
    }
}

#[derive(Debug, Default)]
pub(super) struct Store {
    pub(super) entries: Vec<Entry>,
}

impl Store {
    pub(super) fn from_tree(
        root: &mut Node,
        joins_by_path: &BTreeMap<String, Vec<Join>>,
    ) -> (Self, usize) {
        let mut store = Self::default();
        let root_id = store.push_node(root, None, joins_by_path);
        (store, root_id)
    }

    fn push_node(
        &mut self,
        node: &mut Node,
        home: Option<usize>,
        joins_by_path: &BTreeMap<String, Vec<Join>>,
    ) -> usize {
        let id = self.entries.len();
        let joins = joins_by_path.get(&node.path).cloned().unwrap_or_default();
        let entry = Entry {
            name: node.name.clone(),
            path: node.path.clone(),
            of: node.of.clone(),
            solid: node.solid,
            cut: node.cut,
            fused: node.fused,
            facts: node.facts.clone(),
            pieces: std::mem::take(&mut node.pieces),
            piece_kinds: std::mem::take(&mut node.piece_kinds),
            piece_edge_kinds: std::mem::take(&mut node.piece_edge_kinds),
            home,
            children: Vec::new(),
            joins,
            exports: Vec::new(),
            gone: node.gone.clone(),
        };
        self.entries.push(entry);
        let mut child_ids = Vec::with_capacity(node.nodes.len());
        for child in &mut node.nodes {
            child_ids.push(self.push_node(child, Some(id), joins_by_path));
        }
        if let Some(slot) = self.entries.get_mut(id) {
            slot.children = child_ids;
        }
        id
    }

    pub(super) fn get(&self, id: usize) -> Option<&Entry> {
        self.entries.get(id)
    }

    pub(super) fn restore_tree(&mut self, node: &mut Node, id: usize) {
        let mut child_map = std::collections::HashMap::new();
        let child_ids = self
            .entries
            .get(id)
            .map(|entry| entry.children.clone())
            .unwrap_or_default();
        for cid in child_ids {
            if let Some(child_entry) = self.entries.get(cid) {
                let _ = child_map.insert(child_entry.name.clone(), cid);
            }
        }
        if let Some(entry) = self.entries.get_mut(id) {
            node.pieces = std::mem::take(&mut entry.pieces);
            node.piece_kinds = std::mem::take(&mut entry.piece_kinds);
            node.piece_edge_kinds = std::mem::take(&mut entry.piece_edge_kinds);
        }
        for child in &mut node.nodes {
            if let Some(&cid) = child_map.get(&child.name) {
                self.restore_tree(child, cid);
            }
        }
    }
}
