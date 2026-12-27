use std::collections::BTreeSet;

use arc_design::{Design, Node, Value};

use super::graph::library;
use super::speech::{Speech, language, plain};

const COMMON: &str = include_str!("common.txt");
const OWN: &str = "en";
const FEW: usize = 2;
const LONG: usize = 4;
const SHARE: usize = 3;
const ACCENTS: [std::ops::RangeInclusive<char>; 3] = [
    '\u{c0}'..='\u{24f}',
    '\u{400}'..='\u{4ff}',
    '\u{1e00}'..='\u{1eff}',
];

fn words(text: &str) -> Vec<String> {
    let words = text.split(|one: char| !one.is_alphabetic());
    let words = words.filter(|word| !word.is_empty());
    words.map(str::to_lowercase).collect()
}

fn marked(words: &[String]) -> usize {
    let mark = |one: char| ACCENTS.iter().any(|range| range.contains(&one));
    words.iter().filter(|word| word.chars().any(mark)).count()
}

fn english(text: &str) -> bool {
    let words = words(text);
    let (mut own, mut rival) = (0, 0);
    for line in COMMON.lines() {
        let mut known = line.split_whitespace();
        let name = known.next();
        let known: Vec<&str> = known.collect();
        let count = words
            .iter()
            .filter(|word| known.contains(&word.as_str()))
            .count();
        if name == Some(OWN) {
            own = count;
        } else {
            rival = rival.max(count);
        }
    }
    let rival = rival + marked(&words);
    own > rival && (own >= FEW || words.len() >= LONG)
}

fn accented(text: &str) -> bool {
    let words = words(text);
    let count = marked(&words);
    count >= FEW && count * SHARE >= words.len()
}

fn texts<'d>(node: &'d Node, out: &mut BTreeSet<&'d str>) {
    for fact in node.facts.iter().filter(|fact| !fact.hidden) {
        if fact.file.starts_with("std/") {
            continue;
        }
        if let Value::Text(text) = &fact.value {
            out.insert(text);
        }
    }
}

#[must_use]
pub fn strange(design: &Design) -> Vec<String> {
    let speech = Speech::of(&design.root);
    let own = language(&design.root).is_none_or(|name| name.trim().to_lowercase().starts_with(OWN));
    let alien = |text: &str| if own { accented(text) } else { english(text) };
    let (mut said, mut names) = (BTreeSet::new(), BTreeSet::new());
    for node in design.root.walk().filter(|node| !library(node)) {
        texts(node, &mut said);
        for fact in &node.facts {
            let shown = !fact.hidden && matches!(fact.value, Value::Number(_));
            if !shown || fact.file.starts_with("std/") {
                continue;
            }
            let label = speech.label(node, &fact.name, &fact.value);
            let bare = label.eq_ignore_ascii_case(&plain(&fact.name));
            if speech.foreign && bare && fact.name.contains('_') {
                names.insert(format!("{}.{}", node.path, fact.name));
            }
        }
    }
    let origins = design.root.walk().flat_map(|node| &node.facts);
    for fact in origins.filter(|fact| !fact.file.starts_with("std/")) {
        said.extend(fact.origin.as_ref().map(|origin| origin.reason.as_str()));
    }
    for check in design
        .checks
        .iter()
        .filter(|check| !check.file.starts_with("std/"))
    {
        said.extend(check.say.as_deref());
    }
    let said = said.into_iter().filter(|text| alien(&speech.say(text)));
    let quoted = said.map(|text| format!("\"{text}\""));
    let names = names.into_iter().map(|name| format!("`{name}`"));
    quoted.chain(names).collect()
}

#[cfg(test)]
#[path = "strange.test.rs"]
mod tests;
