use std::collections::{BTreeMap, HashSet};
use std::fmt;

use crate::lower::model::{Even, Round, Seat, Shift};
use crate::lower::value::Value;
use arc_solid::{Pose, V3};
use arc_syntax::JoinKind;

use super::cove::Cove;
use super::stand::Stand;

#[derive(Clone, Debug)]
pub(crate) struct RawJoin {
    pub(crate) kind: JoinKind,
    pub(crate) targets: Vec<String>,
    pub(crate) hosts: Vec<String>,
    pub(crate) options: BTreeMap<String, Value>,
}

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
    pub(super) coves: Vec<Cove>,
}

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

pub(super) fn join_chain(join: &RawJoin) -> Vec<NamedPath> {
    join.targets.iter().map(|t| parse_path(t)).collect()
}

pub(super) fn join_host(join: &RawJoin) -> Option<(PlaceKind, NamedPath)> {
    let first = join.hosts.first()?;
    let place = match join.kind {
        JoinKind::In => PlaceKind::In,
        JoinKind::On | JoinKind::Chain => PlaceKind::On,
    };
    Some((place, parse_path(first)))
}

pub(super) fn join_also(join: &RawJoin) -> Vec<NamedPath> {
    join.hosts
        .get(1..)
        .unwrap_or_default()
        .iter()
        .map(|h| parse_path(h))
        .collect()
}

pub(super) fn join_option<'a>(join: &'a RawJoin, name: &str) -> Option<&'a Value> {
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

fn edit_distance(word: &[char], candidate: &str, limit: usize) -> Option<usize> {
    let other: Vec<char> = candidate.chars().collect();
    if word.len().abs_diff(other.len()) > limit {
        return None;
    }
    let mut prev: Vec<usize> = (0..=other.len()).collect();
    let mut curr = vec![0; other.len() + 1];
    for (i, a) in word.iter().enumerate() {
        if let Some(slot) = curr.first_mut() {
            *slot = i + 1;
        }
        let mut best = i + 1;
        for (j, b) in other.iter().enumerate() {
            let cost = usize::from(a != b);
            let del = prev.get(j + 1).copied().unwrap_or(limit + 1) + 1;
            let ins = curr.get(j).copied().unwrap_or(limit + 1) + 1;
            let sub = prev.get(j).copied().unwrap_or(limit + 1) + cost;
            let cell = del.min(ins).min(sub);
            if let Some(slot) = curr.get_mut(j + 1) {
                *slot = cell;
            }
            best = best.min(cell);
        }
        if best > limit {
            return None;
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    let found = prev.last().copied()?;
    (found <= limit).then_some(found)
}

pub(super) fn nearest<'a>(word: &str, known: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    let limit = (word.len() / 3).clamp(1, 3);
    let chars: Vec<char> = word.chars().collect();
    known
        .into_iter()
        .filter_map(|name| edit_distance(&chars, name, limit).map(|cost| (cost, name)))
        .min()
        .map(|(_, name)| name)
}
