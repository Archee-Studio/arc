use arc_machine::Machine;

use super::reads::{Reads, Rule};
use super::things::{Thing, bare, under};

const NOW: usize = 0;
const MANY: usize = 4;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum State {
    Fails,
    Waits,
    Holds,
}

pub(super) struct Said {
    state: State,
    near: usize,
    text: String,
}

impl Said {
    pub(super) fn line(&self) -> String {
        let word = match self.state {
            State::Fails => "fails",
            State::Waits => "not decided yet",
            State::Holds => "holds",
        };
        format!("{word}: {}", self.text)
    }

    pub(super) fn fails(&self) -> bool {
        self.state == State::Fails
    }
}

pub(super) struct Rules<'a> {
    reads: Reads<'a>,
    clashes: Vec<(String, String)>,
}

fn text(rule: &Rule) -> String {
    if rule.expr.is_empty() {
        return rule.said.clone();
    }
    let mut out = rule.expr.clone();
    if !rule.values.is_empty() {
        out.push_str(&format!(" ({})", rule.values.join("; ")));
    }
    if !rule.said.is_empty() {
        out.push_str(&format!(", or else \"{}\"", rule.said));
    }
    match &rule.off {
        Some(name) => format!("passed over by {name}: {out}"),
        None => out,
    }
}

impl<'a> Rules<'a> {
    pub(super) fn of(machine: &Machine, reads: Reads<'a>) -> Self {
        let clashes = arc_paper::run_into(machine).into_iter().filter_map(|line| {
            let (a, b) = line.split_once(" run into each other")?.0.split_once(" and ")?;
            Some((a.to_owned(), b.to_owned()))
        });
        Self { clashes: clashes.collect(), reads }
    }

    fn near(&self, rule: &Rule, thing: &Thing<'_>) -> bool {
        let path = thing.node.path.as_str();
        under(&rule.owner, path) || rule.reads.iter().any(|read| under(read, path))
    }

    fn shares(&self, rule: &Rule, thing: &Thing<'_>) -> bool {
        let sizes = self.reads.sizes.get(&thing.node.path);
        sizes.is_some_and(|sizes| rule.wide.iter().any(|read| sizes.contains(read)))
    }

    pub(super) fn say(&self, things: &[Thing<'_>], page: &[usize], names: &[String], placed: &dyn Fn(usize) -> Option<usize>, at: usize) -> Vec<Said> {
        let mine: Vec<&Thing<'_>> = page.iter().filter_map(|at| things.get(*at)).collect();
        let name = |at: usize| names.get(at).cloned().unwrap_or_default();
        let mut out: Vec<Said> = Vec::new();
        for rule in &self.reads.rules {
            let owner = things.iter().enumerate().find(|(_, thing)| under(&rule.owner, &thing.node.path));
            if owner.is_some_and(|(one, _)| !page.contains(&one)) {
                continue;
            }
            let near = if mine.iter().any(|thing| self.near(rule, thing)) {
                NOW
            } else if owner.is_some() || !mine.iter().any(|thing| self.shares(rule, thing)) {
                continue;
            } else {
                let all: Vec<usize> = things.iter().enumerate().filter(|(_, thing)| self.shares(rule, thing)).map(|(one, _)| one).collect();
                let first = all.iter().filter_map(|one| placed(*one)).min();
                if all.len() * MANY > things.len() && first != Some(at) {
                    continue;
                }
                all.len()
            };
            let last = if owner.is_some() {
                None
            } else {
                let waits = things.iter().enumerate().filter(|(_, thing)| rule.reads.iter().any(|read| under(read, &thing.node.path)));
                waits.filter_map(|(one, _)| Some((one, placed(one)?))).filter(|(_, page)| *page > at).max_by_key(|(_, page)| *page)
            };
            let (state, tail) = match last {
                Some((one, page)) => (State::Waits, format!("; needs {}, page {}", name(one), page + 1)),
                None if rule.passed => (State::Holds, String::new()),
                None => (State::Fails, String::new()),
            };
            let text = text(rule) + &tail;
            if !out.iter().any(|known| known.text == text) {
                out.push(Said { state, near, text });
            }
        }
        let is_mine = |path: &str| mine.iter().any(|thing| under(path, &thing.node.path));
        let mut met = Vec::new();
        for (a, b) in &self.clashes {
            let other = match (is_mine(a), is_mine(b)) {
                (true, _) => b,
                (_, true) => a,
                _ => continue,
            };
            let Some((one, _)) = things.iter().enumerate().find(|(_, thing)| under(bare(other), &thing.node.path)) else {
                continue;
            };
            if placed(one).is_some_and(|page| page <= at) && !met.contains(&name(one)) {
                met.push(name(one));
            }
        }
        let (state, text) = if met.is_empty() {
            (State::Holds, "runs into nothing placed so far".to_owned())
        } else {
            (State::Fails, format!("must run into nothing, but runs into {}", met.join(", ")))
        };
        out.push(Said { state, near: NOW, text });
        out.sort_by_key(|said| (said.state, said.near));
        out
    }
}
