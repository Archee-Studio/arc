mod bite;
mod body;
mod room;

use std::collections::BTreeMap;

use arc_compiler::syntax::JoinKind;
use arc_kernel::geom::TopoId;
use arc_kernel::mesh::under;
use arc_kernel::solid::{Body, Box3, FeatureKind, Pose, Shape, Trim, V3};

use crate::error::MachineError;
use super::value::{Quantity, Value};

pub use bite::bites;
pub use body::bodies;

#[derive(Clone, Debug, PartialEq)]
pub struct Shift {
    pub name: &'static str,
    pub size: Quantity,
    pub from: V3,
    pub to: V3,
    pub stated: bool,
    pub middle: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Even {
    pub from: V3,
    pub to: V3,
    pub middle: V3,
    pub host: Box3,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Moved {
    pub name: String,
    pub by: f64,
    pub design: Design,
    pub bodies: Vec<Body>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Fact {
    pub name: String,
    pub value: Value,
    pub input: bool,
    pub hidden: bool,
    pub per: Option<String>,
}

impl Fact {
    #[must_use]
    pub fn new(name: String, value: Value, input: bool, hidden: bool) -> Self {
        Self {
            name,
            value,
            input,
            hidden,
            per: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub shape: Shape,
    pub pose: Pose,
    pub cut: bool,
    pub trims: Vec<Trim>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Round {
    pub size: f64,
    pub pieces: Vec<Piece>,
    pub kind: FeatureKind,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Seat {
    pub hosts: Vec<String>,
    pub lifted: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Join {
    pub kind: JoinKind,
    pub targets: Vec<String>,
    pub hosts: Vec<String>,
    pub options: BTreeMap<String, Value>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub path: String,
    pub on: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub name: String,
    pub path: String,
    pub of: String,
    pub solid: bool,
    pub cut: bool,
    pub fused: bool,
    pub facts: Vec<Fact>,
    pub poses: Vec<Pose>,
    pub pieces: Vec<Piece>,
    pub piece_kinds: Vec<FeatureKind>,
    pub piece_edge_kinds: Vec<Vec<FeatureKind>>,
    pub host: Option<String>,
    pub seat: Seat,
    pub sunk: Option<Pose>,
    pub loose: bool,
    pub shifts: Vec<Shift>,
    pub evens: Vec<Even>,
    pub rounds: Vec<Round>,
    pub rests: Vec<String>,
    pub role: Option<String>,
    pub topo_id: Option<TopoId>,
    pub paper: Option<Value>,
    pub gone: Vec<String>,
    pub per: Option<String>,
    pub joins: Vec<Join>,
    pub nodes: Vec<Self>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Design {
    pub root: Node,
    pub overlaps: Vec<(String, String)>,
    pub shared: Vec<Vec<String>>,
    pub order: Vec<Step>,
}

pub type Fields = Vec<(String, Value)>;

pub fn put(fields: &mut Fields, name: &str, value: Value) {
    match fields.iter_mut().find(|(known, _)| known == name) {
        Some((_, known)) => *known = value,
        None => fields.push((name.to_owned(), value)),
    }
}

impl Design {
    pub fn bodies(&self) -> Result<Vec<Body>, MachineError> {
        bodies(&self.root)
            .map_err(|(message, fix)| MachineError::Design(format!("{message}; {fix}")))
    }

    #[must_use]
    pub fn stated(&self, bodies: &[Body]) -> Vec<Vec<String>> {
        let bare = |path: &str| path.split('#').next().unwrap_or(path).to_owned();
        let own = |name: &String| {
            if bodies.iter().any(|body| under(&body.path, name)) {
                return name.clone();
            }
            let holds = |body: &&Body| body.leaves.iter().any(|leaf| bare(&leaf.path) == *name);
            let body = bodies.iter().find(holds);
            body.map_or_else(|| name.clone(), |body| format!("{}#", bare(&body.path)))
        };
        let pairs = self.overlaps.iter().map(|(a, b)| vec![own(a), own(b)]);
        let groups = self.shared.iter().map(|group| group.iter().map(own).collect());
        groups.chain(pairs).collect()
    }

    #[must_use]
    pub fn part(&self, rest: &str) -> Option<Self> {
        let mut root = self.root.find(rest)?.clone();
        root.poses = vec![Pose::default()];
        root.host = None;
        Some(Self {
            root,
            overlaps: self.overlaps.clone(),
            shared: self.shared.clone(),
            order: self.order.clone(),
        })
    }
}

impl Node {
    #[must_use]
    pub fn own_text(&self, name: &str) -> Option<&str> {
        let text = self.fact(name).and_then(Value::text).map(str::trim);
        text.filter(|text| !text.is_empty())
    }

    #[must_use]
    pub fn stated(&self, path: &str, name: &str) -> Option<String> {
        self.inherited(path, |node| node.own_text(name).map(str::to_owned))
    }

    #[must_use]
    pub fn fact(&self, name: &str) -> Option<&Value> {
        self.facts
            .iter()
            .find(|fact| fact.name == name)
            .map(|fact| &fact.value)
    }

    #[must_use]
    pub fn told(of: &str, path: String, facts: Vec<(&str, Value)>) -> Self {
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
            fused: false,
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
            paper: None,
            gone: Vec::new(),
            per: None,
            joins: Vec::new(),
            nodes: Vec::new(),
        }
    }

    #[must_use]
    pub fn hint(&self, engine: &str, name: &str) -> Option<&Value> {
        self.fact(engine)?.field(name)
    }

    #[must_use]
    pub fn find(&self, path: &str) -> Option<&Self> {
        if path.is_empty() {
            return Some(self);
        }
        let (first, rest) = path.split_once('.').unwrap_or((path, ""));
        self.nodes
            .iter()
            .find(|node| node.name == first)
            .and_then(|node| node.find(rest))
    }

    pub fn inherited<T>(&self, path: &str, own: impl Fn(&Self) -> Option<T>) -> Option<T> {
        let rest = path.strip_prefix(self.path.as_str())?;
        if !rest.is_empty() && !rest.starts_with(['.', '#']) {
            return None;
        }
        let mut node = self;
        let mut found = own(self);
        let names = rest.split('#').next()?.split('.');
        for name in names.filter(|name| !name.is_empty()) {
            let Some(next) = node.find(name) else { break };
            node = next;
            found = own(node).or(found);
        }
        found
    }

    #[must_use]
    pub fn mesh_hint(&self, a: &str, b: &str) -> Option<String> {
        let sized = |node: &Self, name: &str| node.fact(name).and_then(Value::number).is_some();
        let gear = |node: &Self| (sized(node, "module") && sized(node, "teeth")).then_some(());
        self.inherited(a, gear).and(self.inherited(b, gear))?;
        let plain = |path: &str| path.split('#').next().unwrap_or_default().to_owned();
        let (a, b) = (plain(a), plain(b));
        let same = a.split('.').zip(b.split('.')).take_while(|(one, two)| one == two).count();
        let own = |path: &str| path.split('.').skip(same).collect::<Vec<_>>().join(".");
        let (one, two) = (own(&a), own(&b));
        let apart = !one.is_empty() && !two.is_empty();
        apart.then(|| format!("two gears that run together are joined: join {one} on {two} {{ mesh = true }}"))
    }

    pub fn walk(&self) -> Box<dyn Iterator<Item = &Self> + '_> {
        Box::new(std::iter::once(self).chain(self.nodes.iter().flat_map(Self::walk)))
    }
}
