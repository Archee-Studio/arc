use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::{Arc, OnceLock};

use arc_design::{Design, Node, share};
use arc_rules::{CompiledRules, Idle};
use arc_syntax::{Lines as _, Source, nearest, parse};
use serde::Serialize;

use crate::ask::note::{Note, note};
use crate::engine::{self, Run};
use crate::gap::stray;
use crate::show::weigh;
use crate::strength;
use crate::verify::Detail;

const SHOWN: usize = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Skip {
    Strength,
    Rule,
    Record,
    Judged,
    Engine,
    Never,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Unchecked {
    pub kind: Skip,
    pub name: String,
    pub why: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fix: Option<String>,
}

pub(crate) fn skip(kind: Skip, name: impl Into<String>, why: impl Into<String>) -> Unchecked {
    Unchecked {
        kind,
        name: name.into(),
        why: why.into(),
        fix: None,
    }
}

pub(crate) fn bare(design: &Design) -> Note {
    note(
        design,
        &design.root.path,
        "no rule file was given, so no shop rule was tested; this is no fault".to_owned(),
        "to test shop rules too, name a rule file after the design: `arc verify FILE std/shop.arql`",
    )
}

pub(crate) fn rules(idle: &[Idle]) -> Vec<Unchecked> {
    let idle = idle.iter().map(|idle| {
        let kinds: Vec<String> = idle.kinds.iter().map(|kind| format!("`{kind}`")).collect();
        let why = format!(
            "{}:{} matched no {}",
            idle.file,
            idle.line,
            kinds.join(" with ")
        );
        skip(Skip::Rule, idle.rule.as_str(), why)
    });
    idle.collect()
}

fn readers() -> &'static BTreeMap<String, BTreeSet<&'static str>> {
    static READERS: OnceLock<BTreeMap<String, BTreeSet<&'static str>>> = OnceLock::new();
    READERS.get_or_init(|| {
        let mut all: BTreeMap<String, BTreeSet<&'static str>> = BTreeMap::new();
        for &(file, text) in &share().rules {
            let compiled = CompiledRules::parse(&Source::new(file, text));
            for kind in compiled.kinds() {
                all.entry(kind.to_owned()).or_default().insert(file);
            }
        }
        all
    })
}

fn reader(node: &Node) -> Option<String> {
    let record = node.of.as_str();
    if let Some(files) = readers().get(record) {
        let uses: Vec<String> = files.iter().map(|file| format!("`std/{file}`")).collect();
        let first = files.first().copied().unwrap_or_default();
        return Some(format!(
            "{} reads it: `arc verify FILE std/{first}`",
            uses.join(" or ")
        ));
    }
    if node.facts.iter().any(|one| one.file.starts_with("std/")) {
        return None;
    }
    let near = nearest(record, readers().keys().map(String::as_str));
    Some(near.map_or_else(
        || "nothing reads it, so give it a `check` or a rule of your own".to_owned(),
        |near| format!("std rules read `{near}`, so rename it if that is what it is"),
    ))
}

pub(crate) fn records(
    design: &Design,
    rules: &[CompiledRules],
    reached: &BTreeSet<String>,
) -> Vec<Unchecked> {
    let kinds: BTreeSet<&str> = rules.iter().flat_map(CompiledRules::kinds).collect();
    let mut out = Vec::new();
    for node in design.root.walk() {
        for child in &node.nodes {
            let read = !child.data()
                || !design.unread.contains(&child.path)
                || kinds.contains(child.of.as_str())
                || reached.contains(&child.path);
            let fact = node.facts.iter().find(|fact| fact.name == child.name);
            let Some(fact) = fact.filter(|fact| !read && !fact.file.starts_with("std/")) else {
                continue;
            };
            let Some(fix) = reader(child) else {
                continue;
            };
            let why = format!(
                "{}:{}: no rule used here and no engine reads this `{}` record; {fix}",
                fact.file, fact.line, child.of
            );
            out.push(Unchecked {
                fix: Some(fix),
                ..skip(Skip::Record, child.path.as_str(), why)
            });
        }
    }
    out
}

pub(crate) fn near(file: &str, given: &[Arc<Source>]) -> Option<Unchecked> {
    let folder = Path::new(file).parent().filter(|_| given.is_empty())?;
    let folder = if folder.as_os_str().is_empty() {
        Path::new(".")
    } else {
        folder
    };
    let names = ruled(folder);
    let why = format!(
        "not run on one file; `arc verify {}` runs them",
        folder.display()
    );
    (!names.is_empty()).then(|| skip(Skip::Rule, names.join(", "), why))
}

pub(crate) fn ruled(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            let known = path.extension().is_some_and(|kind| kind == "arql");
            let text = std::fs::read_to_string(&path).ok().filter(|_| known)?;
            let name = path.file_name()?.to_string_lossy().into_owned();
            let (file, _) = parse(&Source::new(name.as_str(), text));
            (!file.rules.is_empty()).then_some(name)
        })
        .collect();
    names.sort();
    names
}

pub(crate) fn list(design: &Design, runs: &[Run]) -> Vec<Unchecked> {
    let near = stray::near(design).into_iter().filter(|near| !near.sure);
    let mut out = strength::open(design);
    let near = near.map(|near| {
        let name = format!("{}.{}", near.node.path, near.fact.name);
        let why = format!("no engine reads it; did you mean `{}`?", near.hint.name);
        skip(Skip::Record, name, why)
    });
    out.extend(near);
    out.extend(weigh::strangers(design).into_iter().map(strange));
    out.extend(
        engine::skipped(runs)
            .into_iter()
            .map(|(name, why)| skip(Skip::Judged, name, why)),
    );
    let idle = engine::idle(runs).into_iter();
    out.extend(idle.map(|name| skip(Skip::Engine, name, "no part has a record for it")));
    out
}

fn strange(one: weigh::Stranger) -> Unchecked {
    let near = if one.closest.is_empty() {
        "`arc read std/material.arcl material --source` lists the grades".to_owned()
    } else {
        format!("closest grades: {}", one.closest.join(", "))
    };
    let why = format!(
        "std/material does not know `{}`, so mass and stiffness are unknown; {near}; or give `density`",
        one.material
    );
    skip(Skip::Record, one.path, why)
}

pub(crate) fn show(all: &[Unchecked], detail: Detail, out: &mut String) {
    let mut groups: Vec<(&str, Vec<&str>)> = Vec::new();
    let whole = detail == Detail::Full;
    let idle = all.iter().filter(|one| one.kind == Skip::Engine).count();
    let listed = all
        .iter()
        .filter(|one| one.kind != Skip::Strength && (whole || one.kind != Skip::Engine));
    let records = listed.clone().filter(|one| one.kind == Skip::Record);
    for one in records.chain(listed.filter(|one| one.kind != Skip::Record)) {
        match groups.iter_mut().find(|(why, _)| *why == one.why) {
            Some((_, names)) if !names.contains(&one.name.as_str()) => names.push(&one.name),
            Some(_) => {}
            None => groups.push((&one.why, vec![&one.name])),
        }
    }
    let rest = !whole && idle > 0;
    if groups.is_empty() && rest {
        out.line(format_args!("not checked: {}", quiet(idle)));
        return;
    }
    out.line(format_args!("not checked:"));
    for (why, names) in groups.iter().take(SHOWN) {
        out.line(format_args!("  {}: {why}", names.join(", ")));
    }
    if groups.len() > SHOWN {
        out.line(format_args!(
            "  and {} more, in `unchecked` of --json",
            groups.len() - SHOWN
        ));
    }
    if rest {
        out.line(format_args!("  {}", quiet(idle)));
    }
}

fn quiet(idle: usize) -> String {
    format!("{idle} engines had nothing to check; --full names them")
}

pub(crate) fn merged(all: &BTreeMap<String, Vec<Unchecked>>) -> Vec<Unchecked> {
    let mut counts: BTreeMap<&Unchecked, usize> = BTreeMap::new();
    for one in all.values().flatten() {
        *counts.entry(one).or_default() += 1;
    }
    let shown = counts.into_iter().map(|(one, count)| {
        let why = if count == all.len() {
            one.why.clone()
        } else {
            format!("{} (in {count} of {} designs)", one.why, all.len())
        };
        Unchecked { why, ..one.clone() }
    });
    shown.collect()
}
