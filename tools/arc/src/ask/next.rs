use arc_design::{Assumption, Design, KINDS, Value};
use arc_solid::Body;
use arc_syntax::{Basis, Lines as _, Report};

use crate::failure::Failure;
use crate::help::search::{Group, entries};
use crate::verify::under;

const MOST: usize = 2;
const TELLING: usize = 3;

pub(crate) const SIZES: &str =
    "next: `arc search choosing sizes` shows how to add, move or hide one dimension";

pub(crate) const CHOICES: &str = "next: `arc --skill draw` settles views, cuts, sizes, fits and surface marks; nothing in `cad` chose them yet";

pub(crate) const THEIRS: &str =
    "next: `arc --skill autocad` before you change it: what to keep, and an edit to copy";

fn split(path: &str) -> (&str, &str) {
    path.rsplit_once('.').unwrap_or(("", path))
}

fn query(design: &Design, path: &str, value: &Value) -> Option<String> {
    let (owner, name) = split(path);
    if !name.split('_').any(|word| word.len() >= TELLING) {
        return None;
    }
    let owner = design
        .root
        .walk()
        .find(|node| node.path == owner)
        .map_or("", |node| node.of.as_str());
    let unit = value.number().map(|number| number.shown().1);
    let mut words: Vec<&str> = Vec::new();
    for word in owner.split('_').chain(name.split('_')) {
        if !word.is_empty() && !words.contains(&word) {
            words.push(word);
        }
    }
    words.extend(unit.as_deref().filter(|unit| !unit.is_empty()));
    Some(words.join(" "))
}

pub(crate) fn look_up(design: &Design, path: &str, value: &Value) -> Option<String> {
    let query = query(design, path, value)?;
    let (_, name) = split(path);
    Some(format!(
        "next: search \"{query}\" in the library or a handbook, then write {name} = VALUE given \"SOURCE, page\""
    ))
}

pub(crate) fn after_verify(
    design: &Design,
    failures: &[Failure],
    assumptions: &[Assumption],
) -> Vec<String> {
    let assumed = |basis: Basis| basis == Basis::Assumed;
    let blamed = failures
        .iter()
        .flat_map(|failure| &failure.inputs)
        .filter(|lever| lever.origin.as_ref().is_some_and(|one| assumed(one.basis)))
        .filter_map(|lever| Some((lever.paths.first()?, &lever.value)));
    let heavy = assumptions
        .iter()
        .filter(|one| one.checks + one.values > 0)
        .filter_map(|one| Some((one.paths.first()?, &one.value)));
    let mut out: Vec<String> = Vec::new();
    for (path, value) in blamed.chain(heavy) {
        if let Some(line) = look_up(design, path, value)
            && !out.contains(&line)
        {
            out.push(line);
        }
        if out.len() == MOST {
            break;
        }
    }
    out
}

pub(crate) fn landing(file: &str, bodies: &[Body], at: &str) -> String {
    let piece = bodies
        .iter()
        .filter(|_| bodies.len() > 1)
        .find(|body| under(at, &body.path))
        .map_or_else(String::new, |body| format!(" {}", body.path));
    format!("next: `arc read {file}{piece}` says where each hole and solid landed")
}

pub(crate) fn after_fault(reports: &[Report]) -> Option<String> {
    after_line(&reports.first()?.text)
}

pub(crate) fn after_line(line: &str) -> Option<String> {
    let words = line.split(|letter: char| !(letter.is_ascii_alphanumeric() || letter == '_'));
    let words: Vec<&str> = words.filter(|word| !word.is_empty()).collect();
    if words.contains(&"cad") {
        return Some(
            "next: `arc --skill sheet` lists every drawing hint with an example".to_owned(),
        );
    }
    if words.first() == Some(&"join") {
        return Some("next: `arc search joins` shows every way to place a thing".to_owned());
    }
    let shape = KINDS.iter().find(|kind| words.contains(&kind.name));
    if shape.is_some_and(|kind| kind.slots.iter().any(|slot| slot.name == "outline")) {
        return Some(
            "next: `arc search outlines` shows corners, arcs and which way round".to_owned(),
        );
    }
    let known = entries().into_iter().find(|entry| {
        matches!(entry.group, Group::Solid | Group::Part) && words.contains(&entry.name.as_str())
    });
    known.map(|entry| format!("next: `arc search {}` shows what it takes", entry.name))
}

pub(crate) fn tell(lines: &[String], out: &mut String) {
    for line in lines.iter().take(MOST) {
        out.line(format_args!("{line}"));
    }
}

pub(crate) fn can_change(file: &str) -> bool {
    !file.starts_with("std/")
        && std::fs::metadata(file).is_ok_and(|meta| !meta.permissions().readonly())
}
