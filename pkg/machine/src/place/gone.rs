use std::collections::{HashMap, HashSet};

use crate::value::Value;

use super::Placer;
use super::fields::NUMBERS;
use super::types::{Found, Join, Wrong, join_option};
use super::way::Way;

fn named(raw: &str) -> Option<&str> {
    raw.split('.').next().filter(|name| !name.is_empty())
}

fn names(join: &Join) -> impl Iterator<Item = &str> {
    join.targets
        .iter()
        .chain(&join.hosts)
        .filter_map(|raw| named(raw))
}

pub(super) fn touches(join: &Join, gone: &HashSet<String>) -> bool {
    !gone.is_empty() && names(join).any(|name| gone.contains(name))
}

fn closure<'a>(joins: &'a [Join], mut pending: Vec<&'a str>) -> HashSet<String> {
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
    pub(super) fn join_active(&self, join: &Join) -> Found<bool> {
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
        let entry = self.entry(id)?;
        let joins = entry.joins.clone();
        let mut pending: Vec<&str> = entry.gone.iter().map(String::as_str).collect();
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
            let none = |(name, value): (&String, &Value)| {
                let place = NUMBERS.contains(&name.as_str()) || Way::named(name).is_some();
                place && matches!(value, Value::List(items) if items.is_empty())
            };
            if join.options.iter().any(none) {
                pending.extend(join.targets.iter().filter_map(|raw| named(raw)));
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
