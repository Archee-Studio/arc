use arc_solid::Pose;

use super::{Design, Fact, Node, Rim, Seat, WorldFrame, frame};
use crate::value::Value;

impl Design {
    #[must_use]
    pub fn part(&self, rest: &str) -> Option<Self> {
        let mut root = self.root.find(rest)?.clone();
        root.poses = vec![Pose::default()];
        root.host = None;
        frame::resolve(&mut root, &Pose::default());
        let keep = format!("{}.", root.path);
        let path = &root.path;
        let checks = self
            .checks
            .iter()
            .filter(|check| check.path == *path || check.path.starts_with(&keep))
            .cloned()
            .collect();
        let mut out = Self {
            arc: self.arc.clone(),
            file: self.file.clone(),
            root,
            checks,
            overlaps: self.overlaps.clone(),
            origins: self.origins.clone(),
            bases: self.bases.clone(),
            meets: self.meets.clone(),
            study: self.study.clone(),
            unread: self.unread.clone(),
            inferences: self.inferences.clone(),
        };
        out.trim();
        Some(out)
    }

    #[must_use]
    pub fn line(&self, path: &str) -> Option<(&str, usize)> {
        let path = path.split('#').next()?;
        let rest = path.strip_prefix(self.root.path.as_str())?;
        let mut node = &self.root;
        let mut found = None;
        for name in rest.split('.').filter(|name| !name.is_empty()) {
            let fact = node.facts.iter().find(|fact| fact.name == name)?;
            found = Some((fact.file.as_str(), fact.line));
            node = node.nodes.iter().find(|child| child.name == name)?;
        }
        found
    }
}

impl Node {
    #[must_use]
    pub fn fact(&self, name: &str) -> Option<&Value> {
        self.facts
            .iter()
            .find(|fact| fact.name == name)
            .map(|fact| &fact.value)
    }

    #[must_use]
    pub fn told(of: &str, path: String, facts: Vec<(&str, Value)>) -> Self {
        let fact = |(name, value): (&str, Value)| Fact {
            name: name.to_owned(),
            value,
            formula: String::new(),
            input: false,
            hidden: false,
            file: String::new(),
            line: 0,
            spot: None,
            origin: None,
            rests: Vec::new(),
        };
        Self {
            name: path.clone(),
            path,
            of: of.to_owned(),
            solid: true,
            cut: false,
            facts: facts.into_iter().map(fact).collect(),
            poses: vec![Pose::default()],
            pieces: Vec::new(),
            piece_kinds: Vec::new(),
            piece_edge_kinds: Vec::new(),
            host: None,
            seat: Seat::default(),
            sunk: None,
            loose: false,
            rim: Rim::Whole,
            shifts: Vec::new(),
            evens: Vec::new(),
            rounds: Vec::new(),
            rests: Vec::new(),
            role: None,
            frame: Some(WorldFrame::from_pose(&Pose::default())),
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

    #[must_use]
    pub fn alike(&self, other: &Self) -> bool {
        let inner = self.nodes.iter().zip(&other.nodes);
        self.of == other.of
            && self.pieces == other.pieces
            && self.rounds == other.rounds
            && self.nodes.len() == other.nodes.len()
            && inner
                .into_iter()
                .all(|(a, b)| a.poses == b.poses && a.alike(b))
    }

    #[must_use]
    pub fn copies(&self, part: &Self) -> usize {
        if self.alike(part) {
            return self.poses.len();
        }
        let inner: usize = self.nodes.iter().map(|node| node.copies(part)).sum();
        inner * self.poses.len()
    }

    pub fn walk(&self) -> Box<dyn Iterator<Item = &Self> + '_> {
        Box::new(std::iter::once(self).chain(self.nodes.iter().flat_map(Self::walk)))
    }
}
