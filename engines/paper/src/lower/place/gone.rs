use std::collections::{HashMap, HashSet};

use crate::lower::value::Value;

use super::Placer;
use super::types::{Found, RawJoin, Wrong, join_option};

fn named(raw: &str) -> Option<&str> {
    raw.split('.').next().filter(|name| !name.is_empty())
}

fn names(join: &RawJoin) -> impl Iterator<Item = &str> {
    join.targets
        .iter()
        .chain(&join.hosts)
        .filter_map(|raw| named(raw))
}

pub(super) fn touches(join: &RawJoin, gone: &HashSet<String>) -> bool {
    !gone.is_empty() && names(join).any(|name| gone.contains(name))
}

fn closure<'a>(joins: &'a [RawJoin], mut pending: Vec<&'a str>) -> HashSet<String> {
    let mut gone = HashSet::new();
    if pending.is_empty() {
        return gone;
    }
    let mut users: HashMap<&str, Vec<usize>> = HashMap::new();
    let mut chains = Vec::new();
    for join in joins {
        if !join.hosts.is_empty() {
            for name in names(join) {
                users.entry(name).or_default().push(chains.len());
            }
            chains.push(Some(&join.targets));
        }
    }
    while let Some(name) = pending.pop() {
        if gone.contains(name) {
            continue;
        }
        let _ = gone.insert(name.to_owned());
        for &index in users.get(name).into_iter().flatten() {
            if let Some(chain) = chains.get_mut(index).and_then(Option::take) {
                pending.extend(chain.iter().filter_map(|raw| named(raw)));
            }
        }
    }
    gone
}

impl Placer<'_> {
    pub(super) fn join_active(&self, join: &RawJoin) -> Found<bool> {
        let Some(val) = join_option(join, "when") else {
            return Ok(true);
        };
        match val.flag() {
            Some(flag) => Ok(flag),
            None => Err(Wrong::new(
                format!("`when` condition needs true or false, got {}", val.what()),
                "write a boolean condition such as `when use_seal { join ... }`",
            )),
        }
    }

    pub(super) fn gone(&self, id: usize) -> Found<HashSet<String>> {
        let joins = self.entry(id)?.joins.clone();
        let mut pending = Vec::new();
        for join in &joins {
            if !self.join_active(join)? {
                let has_other_join = joins.iter().any(|other| {
                    join_option(other, "when").is_none()
                        && other
                            .targets
                            .iter()
                            .any(|p| join.targets.iter().any(|q| named(p) == named(q)))
                });
                if !has_other_join {
                    pending.extend(join.targets.iter().filter_map(|raw| named(raw)));
                }
                continue;
            }
            let Some(val) = join_option(join, "count") else {
                continue;
            };
            let items = match val {
                Value::List(items) => items.as_slice(),
                other => std::slice::from_ref(other),
            };
            let none = |item: &Value| item.number().is_some_and(|size| size.base == 0.0);
            if items.iter().any(none) {
                pending.extend(join.targets.iter().filter_map(|raw| named(raw)));
            }
        }
        Ok(closure(&joins, pending))
    }
}
