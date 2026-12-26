use arc_design::{Design, Fact, Hint, Holds, Node, Value, Word};

use crate::folder::record::{Cause, Problem};
use crate::help::words::HINTS;

pub(crate) fn problem(node: &Node, fact: &Fact, message: String, fix: String) -> Problem {
    Problem {
        cause: Cause::Engine,
        file: fact.file.clone(),
        line: fact.line,
        at: node.path.clone(),
        message,
        fix,
    }
}

const LONG_NAME: usize = 6;

fn close(name: &str) -> Option<&'static Hint> {
    if HINTS.iter().any(|hint| hint.name == name) {
        return None;
    }
    let letters = |word: &str| {
        let mut letters: Vec<char> = word.chars().collect();
        letters.sort_unstable();
        letters
    };
    let swapped = |hint: &&Hint| letters(hint.name) == letters(name);
    let typo = |hint: &'static Hint| {
        let short = name.chars().count().min(hint.name.chars().count());
        let allowed = if short < LONG_NAME { 1 } else { 2 };
        let edits = crate::suggest::damerau_levenshtein(name, hint.name);
        (edits <= allowed).then_some((edits, hint))
    };
    HINTS.iter().find(swapped).or_else(|| {
        let near = HINTS.iter().filter_map(typo);
        near.min_by_key(|(edits, _)| *edits).map(|(_, hint)| hint)
    })
}

pub(crate) struct Near<'d> {
    pub(crate) node: &'d Node,
    pub(crate) fact: &'d Fact,
    pub(crate) hint: &'static Hint,
    pub(crate) sure: bool,
}

pub(crate) fn near(design: &Design) -> Vec<Near<'_>> {
    let mut out = Vec::new();
    for node in design.root.walk() {
        for fact in &node.facts {
            let Value::Record(fields) = &fact.value else {
                continue;
            };
            let path = format!("{}.{}", node.path, fact.name);
            let Some(hint) = close(&fact.name).filter(|_| design.unread.contains(&path)) else {
                continue;
            };
            let known = |(name, _): &&(String, Value)| hint.words.iter().any(|w| w.name == name);
            let sure = fields.iter().filter(known).count() * 2 > fields.len();
            out.push(Near {
                node,
                fact,
                hint,
                sure,
            });
        }
    }
    out
}

pub(crate) fn names(design: &Design) -> Vec<Problem> {
    let sure = near(design).into_iter().filter(|near| near.sure);
    sure.map(
        |Near {
             node, fact, hint, ..
         }| {
            let (name, known) = (&fact.name, hint.name);
            problem(
                node,
                fact,
                format!("no engine reads `{name}`, so nothing in it was checked"),
                format!("did you mean `{known}`? Give it another name if it is your own data"),
            )
        },
    )
    .collect()
}

fn stray(owner: &str, words: &[Word], value: &Value, out: &mut Vec<(String, String)>) {
    match value {
        Value::List(items) => items.iter().for_each(|item| stray(owner, words, item, out)),
        Value::Record(fields) => {
            for (name, inner) in fields {
                if let Some(word) = words.iter().find(|word| word.name == name) {
                    match word.holds {
                        Holds::Record(words) => stray(name, words, inner, out),
                        Holds::One(known) => one(name, known, inner, out),
                        Holds::Plain(_) | Holds::Place => {}
                    }
                    continue;
                }
                let known: Vec<&str> = words.iter().map(|word| word.name).collect();
                let fix = match crate::suggest::best(name, known.iter().copied()) {
                    Some(near) => format!("did you mean `{near}`?"),
                    None => {
                        let total = known.len();
                        let shown: Vec<&str> = known
                            .into_iter()
                            .take(crate::suggest::MAX_AVAILABLE)
                            .collect();
                        format!(
                            "it takes {}",
                            crate::suggest::format_available(&shown, total)
                        )
                    }
                };
                out.push((format!("`{owner}` takes no `{name}`"), fix));
            }
        }
        _ => {}
    }
}

fn one(name: &str, known: &[&str], value: &Value, out: &mut Vec<(String, String)>) {
    match value {
        Value::List(items) => items.iter().for_each(|item| one(name, known, item, out)),
        Value::Text(text) if !known.contains(&text.as_str()) => out.push((
            format!("`{name}` knows no \"{text}\""),
            format!("use {}", known.join(", ")),
        )),
        _ => {}
    }
}

pub(crate) fn words(design: &Design) -> Vec<Problem> {
    let mut out: Vec<Problem> = Vec::new();
    for node in design.root.walk() {
        for hint in HINTS {
            let Some(fact) = node.facts.iter().find(|fact| fact.name == hint.name) else {
                continue;
            };
            let mut found = Vec::new();
            stray(hint.name, hint.words, &fact.value, &mut found);
            for (message, fix) in found {
                let known = |one: &Problem| {
                    (&one.file, one.line, &one.message) == (&fact.file, fact.line, &message)
                };
                if !out.iter().any(known) {
                    out.push(problem(node, fact, message, fix));
                }
            }
        }
    }
    out
}

#[cfg(test)]
#[path = "stray.test.rs"]
mod tests;
