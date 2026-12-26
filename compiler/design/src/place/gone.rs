use std::collections::{HashMap, HashSet};

use arc_syntax::{Join, Member, Path};

use super::Placer;
use crate::eval::Found;
use crate::value::Value;

fn named(path: &Path) -> Option<&str> {
    path.names.first().map(|name| name.text.as_str())
}

fn names(join: &Join) -> impl Iterator<Item = &str> {
    let host = join.host.iter().map(|(_, path)| path);
    join.chain
        .iter()
        .chain(host)
        .chain(&join.also)
        .filter_map(named)
}

pub(super) fn touches(join: &Join, gone: &HashSet<String>) -> bool {
    !gone.is_empty() && names(join).any(|name| gone.contains(name))
}

fn closure<'a>(members: &[&'a Member], mut pending: Vec<&'a str>) -> HashSet<String> {
    let mut gone = HashSet::new();
    if pending.is_empty() {
        return gone;
    }
    let mut users: HashMap<&str, Vec<usize>> = HashMap::new();
    let mut chains = Vec::new();
    for member in members {
        let Member::Join(join) = member else { continue };
        if join.host.is_some() {
            for name in names(join) {
                users.entry(name).or_default().push(chains.len());
            }
            chains.push(Some(&join.chain));
        }
    }
    while let Some(name) = pending.pop() {
        if gone.contains(name) {
            continue;
        }
        gone.insert(name.to_owned());
        for &index in users.get(name).into_iter().flatten() {
            if let Some(chain) = chains.get_mut(index).and_then(Option::take) {
                pending.extend(chain.iter().filter_map(named));
            }
        }
    }
    gone
}

impl Placer<'_, '_> {
    pub(super) fn join_active(&self, id: usize, join: &Join) -> Found<bool> {
        let Some(cond) = &join.when else {
            return Ok(true);
        };
        let file = self.engine.scope(id)?.file;
        let val = self.engine.eval(id, file, cond)?;
        match val.flag() {
            Some(flag) => Ok(flag),
            None => self.engine.fail(
                file,
                cond.span,
                format!("`when` condition needs true or false, got {}", val.what()),
                "write a boolean condition such as `when use_seal { join ... }`",
            ),
        }
    }

    pub(super) fn gone(&self, id: usize) -> Found<HashSet<String>> {
        let scope = self.engine.scope(id)?;
        let members = self.engine.active_members(id, &scope)?;
        let mut pending = Vec::new();
        for member in &members {
            let Member::Join(join) = *member else {
                continue;
            };
            if !self.join_active(id, join)? {
                let has_other_join = members.iter().any(|other| {
                    let Member::Join(j) = *other else {
                        return false;
                    };
                    j.when.is_none()
                        && j.chain
                            .iter()
                            .any(|p| join.chain.iter().any(|q| named(p) == named(q)))
                });
                if !has_other_join {
                    pending.extend(join.chain.iter().filter_map(named));
                }
                continue;
            }
            let Some(field) = join.fields.iter().find(|field| field.name.text == "count") else {
                continue;
            };
            let items = match self.engine.eval(id, scope.file, &field.value)? {
                Value::List(items) => items,
                other => vec![other],
            };
            let none = |item: &Value| item.number().is_some_and(|size| size.base == 0.0);
            if items.iter().any(none) {
                pending.extend(join.chain.iter().filter_map(named));
            }
        }
        Ok(closure(&members, pending))
    }
}

#[cfg(test)]
#[path = "gone.test.rs"]
mod tests;
