#[cfg(test)]
#[path = "ground.test.rs"]
mod tests;
mod visit;
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::hash::{BuildHasher, RandomState};

use arc_syntax::{Basis, Origin};
use serde::{Deserialize, Serialize};

use crate::eval::{Engine, FastMap, FastSet, HINTS};
use crate::model::{Design, Fact, Node};
use crate::value::Value;

const MAKE: [&str; 3] = ["material", "density", "mass"];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Ground {
    pub path: String,
    pub value: Value,
    #[serde(flatten)]
    pub origin: Origin,
    pub file: String,
    pub line: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Assumption {
    pub paths: Vec<String>,
    pub value: Value,
    pub reason: String,
    pub file: String,
    pub line: usize,
    pub checks: usize,
    pub values: usize,
}

pub(crate) type Users = FastMap<String, FastSet<String>>;

#[derive(Default)]
pub(crate) struct Reads {
    pub(crate) users: RefCell<Users>,
    pub(crate) log: RefCell<Option<Vec<(String, String)>>>,
}

impl Reads {
    pub(crate) fn enable_log(&self) {
        let mut log = self.log.borrow_mut();
        if log.is_none() {
            *log = Some(Vec::new());
        }
    }

    pub(crate) fn mark(&self) -> usize {
        self.log.borrow().as_ref().map_or(0, Vec::len)
    }

    pub(crate) fn since(&self, mark: usize) -> Vec<(String, String)> {
        self.log
            .borrow()
            .as_ref()
            .and_then(|log| log.get(mark..))
            .map_or_else(Vec::new, <[(String, String)]>::to_vec)
    }

    pub(crate) fn record(&self, key: String, user: &str) {
        if user.is_empty() {
            return;
        }
        let mut users = self.users.borrow_mut();
        let mut log = self.log.borrow_mut();
        if let Some(known) = users.get_mut(&key) {
            if known.contains(user) {
                return;
            }
            let owned = user.to_owned();
            if let Some(log) = log.as_mut() {
                log.push((key, owned.clone()));
            }
            known.insert(owned);
            return;
        }
        let owned = user.to_owned();
        if let Some(log) = log.as_mut() {
            log.push((key.clone(), owned.clone()));
        }
        let mut set = FastSet::default();
        set.insert(owned);
        users.insert(key, set);
    }
}

#[derive(Default)]
struct Dependencies {
    visit: usize,
    paths: Vec<String>,
}

type DependenciesByPath<'a> = HashMap<&'a str, Dependencies>;

fn take(rests: &mut DependenciesByPath<'_>, path: &str) -> Vec<String> {
    rests
        .remove(path)
        .map(|entry| entry.paths)
        .unwrap_or_default()
}

impl Engine<'_> {
    pub(crate) fn within<T>(&self, step: String, work: impl FnOnce() -> T) -> T {
        self.trail.borrow_mut().push(step);
        let done = work();
        self.trail.borrow_mut().pop();
        done
    }

    pub(crate) fn read(&self, name: impl FnOnce() -> String) {
        let trail = self.trail.borrow();
        let Some(user) = trail.last() else { return };
        if user.is_empty() {
            return;
        }
        self.reads.record(name(), user);
    }

    pub(crate) fn idle(&self, design: &mut Design) {
        let users = self.reads.users.borrow();
        let mut out = Vec::new();
        for node in design.root.walk() {
            let records = node.facts.iter();
            let records = records.filter(|fact| matches!(fact.value, Value::Record(_)));
            let paths = records.map(|fact| format!("{}.{}", node.path, fact.name));
            out.extend(paths.filter(|path| !users.contains_key(path)));
        }
        let data = design.root.walk().flat_map(|node| &node.nodes);
        let data = data.filter(|node| node.data() && !node.asked(&users));
        out.extend(data.map(|node| node.path.clone()));
        design.unread = out;
    }

    pub(crate) fn ground(&self, design: &mut Design) {
        let mut grounds = Vec::new();
        for node in design.root.walk() {
            for fact in &node.facts {
                if let Some(origin) = &fact.origin {
                    grounds.push(Ground {
                        path: format!("{}.{}", node.path, fact.name),
                        value: fact.value.clone(),
                        origin: origin.clone(),
                        file: fact.file.clone(),
                        line: fact.line,
                    });
                }
            }
        }
        if grounds.is_empty() {
            return;
        }
        let mut rests = DependenciesByPath::new();
        let users = self.reads.users.borrow();
        let mut next = Vec::new();
        for (index, ground) in grounds.iter().enumerate() {
            next.push(ground.path.as_str());
            while let Some(path) = next.pop() {
                for user in users.get(path).into_iter().flatten() {
                    let entry = rests.entry(user.as_str()).or_default();
                    if visit::first(&mut entry.visit, index) {
                        entry.paths.push(ground.path.clone());
                        next.push(user);
                    }
                }
            }
        }
        for (index, check) in design.checks.iter_mut().enumerate() {
            let step = tested(&check.path, index);
            check.rests = take(&mut rests, &step);
        }
        settle(&mut design.root, &mut rests);
        design.origins = grounds;
    }
}

pub(crate) fn tested(path: &str, index: usize) -> String {
    format!("{path} check {index}")
}

pub(crate) fn placed(path: &str) -> String {
    format!("{path} place")
}

fn settle(node: &mut Node, rests: &mut DependenciesByPath<'_>) {
    node.rests = take(rests, &placed(&node.path));
    for fact in &mut node.facts {
        let path = format!("{}.{}", node.path, fact.name);
        fact.rests = take(rests, &path);
    }
    for child in &mut node.nodes {
        settle(child, rests);
    }
}

impl Node {
    #[must_use]
    pub fn data(&self) -> bool {
        let asks = |fact: &Fact| HINTS.contains(&fact.name.as_str());
        let bare = !self.solid && self.pieces.is_empty() && self.nodes.is_empty();
        bare && !self.facts.is_empty() && !self.facts.iter().any(asks)
    }

    fn asked(&self, users: &Users) -> bool {
        let inside = format!("{}.", self.path);
        self.facts.iter().any(|fact| {
            let users = users.get(&format!("{inside}{}", fact.name));
            users
                .into_iter()
                .flatten()
                .any(|user| !user.starts_with(&inside))
        })
    }

    #[must_use]
    pub fn grounds(&self, fact: &Fact) -> Vec<String> {
        let own = fact
            .origin
            .iter()
            .map(|_| format!("{}.{}", self.path, fact.name));
        own.chain(fact.rests.iter().cloned()).collect()
    }

    #[must_use]
    pub fn assumed(&self) -> usize {
        let facts = self.walk().flat_map(|node| &node.facts);
        facts
            .filter(|fact| {
                let origin = fact.origin.as_ref();
                origin.is_some_and(|origin| origin.basis == Basis::Assumed)
            })
            .count()
    }

    #[must_use]
    pub fn formed(&self) -> (BTreeSet<String>, BTreeSet<String>) {
        let mut shape = BTreeSet::new();
        let mut make = BTreeSet::new();
        for node in self.walk() {
            shape.extend(node.rests.iter().cloned());
            for fact in &node.facts {
                if MAKE.contains(&fact.name.as_str()) {
                    make.extend(node.grounds(fact));
                } else if node.solid && !HINTS.contains(&fact.name.as_str()) {
                    shape.extend(node.grounds(fact));
                }
            }
        }
        (shape, make)
    }
}

impl Design {
    pub(crate) fn trim(&mut self) {
        let mut used: HashSet<String> = HashSet::new();
        for node in self.root.walk() {
            used.extend(node.rests.iter().cloned());
            used.extend(node.facts.iter().flat_map(|fact| node.grounds(fact)));
        }
        used.extend(self.checks.iter().flat_map(|check| check.rests.clone()));
        self.origins.retain(|ground| used.contains(&ground.path));
    }

    pub fn under<'d>(&'d self, rests: &'d [String]) -> impl Iterator<Item = &'d Ground> {
        let origins = self.origins.iter();
        origins.filter(|ground| rests.contains(&ground.path))
    }

    #[must_use]
    pub fn unsure(&self, rests: &[String]) -> bool {
        self.under(rests)
            .any(|ground| ground.origin.basis == Basis::Assumed)
    }

    #[must_use]
    pub fn assumptions(&self, tests: &[&[String]]) -> Vec<Assumption> {
        let hash = RandomState::new();
        self.grouped(tests, |value| hash.hash_one(value))
    }

    fn grouped(&self, tests: &[&[String]], fingerprint: impl Fn(&Value) -> u64) -> Vec<Assumption> {
        let mut out: Vec<Assumption> = Vec::new();
        let assumed = |ground: &&Ground| ground.origin.basis == Basis::Assumed;
        let mut groups = HashMap::new();
        let mut paths = HashMap::new();
        for ground in self.origins.iter().filter(assumed) {
            let key = (
                fingerprint(&ground.value),
                &ground.file,
                ground.line,
                &ground.origin.reason,
                ground.path.rsplit('.').next(),
            );
            let matches: &mut Vec<usize> = groups.entry(key).or_default();
            let same = matches
                .iter()
                .copied()
                .find(|&id| out.get(id).is_some_and(|one| one.value == ground.value));
            let id = same.unwrap_or(out.len());
            let ids: &mut Vec<usize> = paths.entry(ground.path.as_str()).or_default();
            ids.push(id);
            if let Some(one) = same.and_then(|id| out.get_mut(id)) {
                one.paths.push(ground.path.clone());
                continue;
            }
            matches.push(id);
            out.push(Assumption {
                paths: vec![ground.path.clone()],
                value: ground.value.clone(),
                reason: ground.origin.reason.clone(),
                file: ground.file.clone(),
                line: ground.line,
                checks: 0,
                values: 0,
            });
        }
        if out.is_empty() {
            return out;
        }
        drop(groups);
        let mut seen = vec![0; out.len()];
        let checks = self
            .checks
            .iter()
            .map(|check| check.rests.as_slice())
            .chain(tests.iter().copied());
        let facts = self
            .root
            .walk()
            .flat_map(|node| &node.facts)
            .filter(|fact| !matches!(fact.value, Value::Thing { .. }));
        let rows = checks
            .map(|rests| (rests, true))
            .chain(facts.map(|fact| (fact.rests.as_slice(), false)));
        for (row, (rests, check)) in rows.enumerate() {
            for path in rests {
                for &id in paths.get(path.as_str()).into_iter().flatten() {
                    if let (Some(stamp), Some(one)) = (seen.get_mut(id), out.get_mut(id))
                        && visit::first(stamp, row)
                    {
                        if check {
                            one.checks += 1;
                        } else {
                            one.values += 1;
                        }
                    }
                }
            }
        }
        out.sort_by_key(|one| std::cmp::Reverse((one.checks + one.values, one.checks)));
        out
    }
}
