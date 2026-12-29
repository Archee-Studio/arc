mod body;

use arc_kernel::geom::TopoId;
use arc_kernel::solid::{Box3, FeatureKind, Pose, Shape, Trim, V3};
use serde::{Deserialize, Deserializer, Serialize};

use super::text::intern;
use super::value::{Quantity, Value};

pub(crate) use body::bodies;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Shift {
    pub(crate) name: &'static str,
    pub(crate) size: Quantity,
    pub(crate) from: V3,
    pub(crate) to: V3,
    pub(crate) stated: bool,
    pub(crate) middle: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Even {
    pub(crate) from: V3,
    pub(crate) to: V3,
    pub(crate) middle: V3,
    pub(crate) host: Box3,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Moved {
    pub(crate) name: String,
    pub(crate) by: f64,
    pub(crate) design: Design,
    pub(crate) bodies: Vec<arc_kernel::solid::Body>,
}

#[derive(Deserialize)]
struct ShiftWire {
    name: String,
    size: Quantity,
    from: V3,
    to: V3,
    stated: bool,
    middle: bool,
}

impl<'de> Deserialize<'de> for Shift {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let moved = ShiftWire::deserialize(from)?;
        Ok(Self {
            name: intern(moved.name),
            size: moved.size,
            from: moved.from,
            to: moved.to,
            stated: moved.stated,
            middle: moved.middle,
        })
    }
}

impl Serialize for Shift {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let size = Value::Number(self.size.clone());
        serializer.collect_map([(self.name, size)])
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Fact {
    pub(crate) name: String,
    pub(crate) value: Value,
    pub(crate) input: bool,
    pub(crate) hidden: bool,
}

impl Fact {
    #[must_use]
    pub(crate) fn new(name: String, value: Value, input: bool, hidden: bool) -> Self {
        Self {
            name,
            value,
            input,
            hidden,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Piece {
    pub(crate) shape: Shape,
    pub(crate) pose: Pose,
    pub(crate) cut: bool,
    pub(crate) trims: Vec<Trim>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Round {
    pub(crate) size: f64,
    pub(crate) pieces: Vec<Piece>,
    pub(crate) kind: FeatureKind,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Seat {
    pub(crate) hosts: Vec<String>,
    pub(crate) lifted: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Node {
    pub(crate) name: String,
    pub(crate) path: String,
    pub(crate) of: String,
    pub(crate) solid: bool,
    pub(crate) cut: bool,
    pub(crate) facts: Vec<Fact>,
    pub(crate) poses: Vec<Pose>,
    pub(crate) pieces: Vec<Piece>,
    pub(crate) piece_kinds: Vec<FeatureKind>,
    pub(crate) piece_edge_kinds: Vec<Vec<FeatureKind>>,
    pub(crate) host: Option<String>,
    pub(crate) seat: Seat,
    pub(crate) sunk: Option<Pose>,
    pub(crate) loose: bool,
    pub(crate) shifts: Vec<Shift>,
    pub(crate) evens: Vec<Even>,
    pub(crate) rounds: Vec<Round>,
    pub(crate) rests: Vec<String>,
    pub(crate) role: Option<String>,
    pub(crate) topo_id: Option<TopoId>,
    pub(crate) nodes: Vec<Self>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Design {
    pub(crate) root: Node,
    pub(crate) overlaps: Vec<(String, String)>,
    pub(crate) shared: Vec<Vec<String>>,
}

impl Design {
    #[must_use]
    pub(crate) fn part(&self, rest: &str) -> Option<Self> {
        let mut root = self.root.find(rest)?.clone();
        root.poses = vec![Pose::default()];
        root.host = None;
        Some(Self {
            root,
            overlaps: self.overlaps.clone(),
            shared: self.shared.clone(),
        })
    }
}

impl Node {
    #[must_use]
    pub(crate) fn fact(&self, name: &str) -> Option<&Value> {
        self.facts
            .iter()
            .find(|fact| fact.name == name)
            .map(|fact| &fact.value)
    }

    #[cfg(test)]
    #[must_use]
    pub(crate) fn told(of: &str, path: String, facts: Vec<(&str, Value)>) -> Self {
        let made = facts
            .into_iter()
            .map(|(name, value)| Fact::new(name.to_owned(), value, false, false))
            .collect();
        Self {
            name: path.clone(),
            path,
            of: of.to_owned(),
            solid: true,
            cut: false,
            facts: made,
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
            nodes: Vec::new(),
        }
    }

    #[must_use]
    pub(crate) fn hint(&self, engine: &str, name: &str) -> Option<&Value> {
        self.fact(engine)?.field(name)
    }

    #[must_use]
    pub(crate) fn find(&self, path: &str) -> Option<&Self> {
        if path.is_empty() {
            return Some(self);
        }
        let (first, rest) = path.split_once('.').unwrap_or((path, ""));
        self.nodes
            .iter()
            .find(|node| node.name == first)
            .and_then(|node| node.find(rest))
    }

    pub(crate) fn walk(&self) -> Box<dyn Iterator<Item = &Self> + '_> {
        Box::new(std::iter::once(self).chain(self.nodes.iter().flat_map(Self::walk)))
    }
}
