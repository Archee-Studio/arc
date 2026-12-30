use std::collections::HashSet;
use std::fmt;

pub(super) use crate::model::Join;
use crate::model::{Even, Round, Seat, Shift};
use crate::value::Value;
use arc_kernel::solid::{Pose, V3};
use arc_compiler::syntax::JoinKind;

use super::cove::Cove;
use super::mesh::Mesh;
use super::stand::Stand;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Wrong {
    pub(crate) message: String,
    pub(crate) fix: String,
}

impl Wrong {
    pub(crate) fn new(message: impl Into<String>, fix: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            fix: fix.into(),
        }
    }
}

impl fmt::Display for Wrong {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.fix.is_empty() {
            f.write_str(&self.message)
        } else {
            write!(f, "{}; {}", self.message, self.fix)
        }
    }
}

impl std::error::Error for Wrong {}

pub(super) type Found<T> = Result<T, Wrong>;
pub(super) type NamedPath = Vec<String>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PlaceKind {
    On,
    In,
}

#[derive(Clone, Debug)]
pub(super) struct Child {
    pub(super) name: String,
    pub(super) id: usize,
    pub(super) poses: Vec<Pose>,
    pub(super) host: Option<String>,
    pub(super) seat: Seat,
    pub(super) sunk: Option<Pose>,
    pub(super) loose: bool,
    pub(super) shifts: Vec<Shift>,
    pub(super) evens: Vec<Even>,
    pub(super) rounds: Vec<Round>,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Placed {
    pub(super) children: Vec<Child>,
    pub(super) positions: std::collections::HashMap<String, usize>,
    pub(super) overlaps: Vec<(String, String)>,
    pub(super) bases: Vec<(String, String)>,
    pub(super) meets: Vec<Vec<String>>,
    pub(super) gone: HashSet<String>,
    pub(super) stands: Vec<Stand>,
    pub(super) meshes: Vec<Mesh>,
    pub(super) rows: Vec<Vec<usize>>,
    pub(super) coves: Vec<Cove>,
    pub(super) said: Vec<(usize, usize)>,
    pub(super) plain: Vec<usize>,
    pub(super) shaped: HashSet<usize>,
    pub(super) order: Vec<(usize, Vec<usize>)>,
}

#[derive(Clone, Debug)]
pub(super) struct Link {
    pub(super) mover: usize,
    pub(super) host: usize,
    pub(super) host_label: Option<String>,
    pub(super) poses: Vec<Pose>,
    pub(super) shifts: Vec<Shift>,
}

pub(super) fn parse_path(raw: &str) -> NamedPath {
    raw.split('.')
        .filter(|seg| !seg.is_empty())
        .map(str::to_owned)
        .collect()
}

pub(super) fn path_text(path: &[String]) -> String {
    path.join(".")
}

pub(super) fn join_chain(join: &Join) -> Vec<NamedPath> {
    join.targets.iter().map(|t| parse_path(t)).collect()
}

pub(super) fn join_host(join: &Join) -> Option<(PlaceKind, NamedPath)> {
    let first = join.hosts.first()?;
    let place = match join.kind {
        JoinKind::In => PlaceKind::In,
        JoinKind::On | JoinKind::Chain => PlaceKind::On,
    };
    Some((place, parse_path(first)))
}

pub(super) fn join_also(join: &Join) -> Vec<NamedPath> {
    join.hosts
        .get(1..)
        .unwrap_or_default()
        .iter()
        .map(|h| parse_path(h))
        .collect()
}

pub(super) fn join_option<'a>(join: &'a Join, name: &str) -> Option<&'a Value> {
    join.options.get(name)
}

pub(super) fn start_of(x: f64) -> Pose {
    Pose::new(V3::new(x, 0.0, 0.0), -V3::X, V3::Y)
}

pub(super) fn end_of(x: f64) -> Pose {
    Pose::new(V3::new(x, 0.0, 0.0), V3::X, V3::Y)
}

pub(super) fn blends(name: &str) -> bool {
    matches!(name, "fillet" | "chamfer")
}
