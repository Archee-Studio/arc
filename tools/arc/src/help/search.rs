mod scan;

use std::sync::OnceLock;

use arc_design::{FUNCTIONS, JOINS, KINDS, WORDS, about, inputs, share};
use arc_syntax::{Part, Source, parse, units};

use self::scan::{scan_parts_file, scan_rules_file};

use crate::Outcome;
use crate::help::guide::section;
use crate::help::rank::rank;
use crate::help::sample::samples;
use crate::help::term::{Term, called, heard};

const GUIDE: &str = "guide";
const LONG: usize = 40;
const CARD: &str = "next: `arc read std/FILE PART` for a part's card, `--source` for its text\n";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Solid,
    Part,
    Rule,
    Function,
    Word,
    Unit,
}

#[derive(Debug, Clone)]
pub struct Entry {
    pub group: Group,
    pub name: String,
    pub form: String,
    pub note: String,
    pub place: String,
}

fn brief(source: &Source, part: &Part) -> String {
    let shown = inputs(source, part).into_iter().map(|(name, form)| {
        if form.len() > name.len() + 3 + LONG {
            format!("{name}?")
        } else {
            form
        }
    });
    format!(
        "{} {{ {} }}",
        part.name.text,
        shown.collect::<Vec<_>>().join(", ")
    )
}

fn carded(mut lines: Vec<String>) -> String {
    if lines.iter().any(|line| line.contains("  [use std/")) {
        lines.push(CARD.to_owned());
    }
    lines.concat()
}

fn parse_parts_chunk(chunk: &[(&'static str, &'static str)]) -> Vec<Entry> {
    let mut out = Vec::new();
    for &(file, text) in chunk {
        if let Some(scanned) = scan_parts_file(file, text) {
            out.extend(scanned);
            continue;
        }
        let source = Source::new(format!("std/{file}"), text);
        let (parsed, _) = parse(&source);
        for part in &parsed.parts {
            out.push(Entry {
                group: Group::Part,
                name: part.name.text.clone(),
                form: brief(&source, part),
                note: about(part).to_owned(),
                place: format!("use std/{}", file.trim_end_matches(".arcl")),
            });
        }
    }
    out
}

fn parse_rules_chunk(chunk: &[(&'static str, &'static str)]) -> Vec<Entry> {
    let mut out = Vec::new();
    for &(file, text) in chunk {
        if let Some(scanned) = scan_rules_file(file, text) {
            out.extend(scanned);
            continue;
        }
        let (parsed, _) = parse(&Source::new(file, text));
        for rule in &parsed.rules {
            out.push(Entry {
                group: Group::Rule,
                name: rule.name.text.clone(),
                form: rule.name.text.clone(),
                note: rule.say.clone().unwrap_or_default(),
                place: format!("arc verify FILE std/{file}"),
            });
        }
    }
    out
}

fn shelf(out: &mut Vec<Entry>) {
    let shared = share();
    let workers = crate::pool::workers();
    let part_chunk = shared.parts.len().div_ceil(workers).max(1);
    let rule_chunk = shared.rules.len().div_ceil(workers).max(1);
    let (part_entries, rule_entries) = crate::pool::join(
        || {
            let chunks: Vec<&[(&'static str, &'static str)]> =
                shared.parts.chunks(part_chunk).collect();
            crate::pool::map_lpt(
                &chunks,
                |chunk| chunk.len(),
                |chunk| parse_parts_chunk(chunk),
            )
        },
        || {
            let chunks: Vec<&[(&'static str, &'static str)]> =
                shared.rules.chunks(rule_chunk).collect();
            crate::pool::map_lpt(
                &chunks,
                |chunk| chunk.len(),
                |chunk| parse_rules_chunk(chunk),
            )
        },
    );
    out.extend(part_entries.into_iter().flatten());
    out.extend(rule_entries.into_iter().flatten());
}

fn cached_entries() -> &'static [Entry] {
    static ENTRIES: OnceLock<Vec<Entry>> = OnceLock::new();
    if let Some(ready) = ENTRIES.get() {
        return ready.as_slice();
    }
    drop(ENTRIES.set(build_entries()));
    ENTRIES.get().map_or(&[], Vec::as_slice)
}

#[must_use]
pub fn entries() -> Vec<Entry> {
    cached_entries().to_vec()
}

fn build_entries() -> Vec<Entry> {
    let plain = |group: Group, name: &str, form: &str, note: &str, place: &str| Entry {
        group,
        name: name.to_owned(),
        form: form.to_owned(),
        note: note.to_owned(),
        place: place.to_owned(),
    };
    let mut out = Vec::new();
    for kind in &KINDS {
        let slots: Vec<String> = kind
            .slots
            .iter()
            .map(|slot| {
                let mark = if slot.need { "" } else { "?" };
                format!("{}{mark}: {}", slot.name, slot.kind)
            })
            .collect();
        out.push(Entry {
            group: Group::Solid,
            name: kind.name.to_owned(),
            form: format!("{} {{ {} }}", kind.name, slots.join(", ")),
            note: kind.about(),
            place: "solid".to_owned(),
        });
    }
    shelf(&mut out);
    for function in FUNCTIONS {
        out.push(plain(
            Group::Function,
            function.name,
            function.form,
            function.note,
            "function",
        ));
    }
    for (form, note) in WORDS {
        let name = form.split(' ').next().unwrap_or("");
        out.push(plain(Group::Word, name, form, note, "word"));
    }
    for word in JOINS {
        out.push(plain(Group::Word, word.name, word.name, word.note, "word"));
    }
    samples(&mut out);
    for (name, note) in units() {
        out.push(plain(Group::Unit, name, name, &note, "unit"));
    }
    out
}

fn listed() -> String {
    let each = entries().into_iter().map(|entry| {
        let note = if entry.note.is_empty() {
            String::new()
        } else {
            format!("\n    {}", entry.note)
        };
        format!("{}  [{}]{note}\n", entry.form, entry.place)
    });
    each.collect()
}

fn meant(term: &Term, text: &str) -> String {
    let next = if term.find == GUIDE {
        "arc --skill".to_owned()
    } else {
        format!("arc search {}", term.find)
    };
    let name = if text.is_ascii() {
        term.name.to_owned()
    } else {
        format!("{} ({})", term.name, term.local)
    };
    format!(
        "{name}\n    {}\n    settle first: {}; then `{next}`\n",
        term.means, term.settle
    )
}

fn part_named(text: &str) -> Option<String> {
    let name = text
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join("_");
    cached_entries()
        .iter()
        .any(|entry| entry.group == Group::Part && entry.name == name)
        .then_some(name)
}

fn carries(line: &str, word: &str) -> bool {
    let name = line.split(' ').next().unwrap_or("");
    line.contains("  [use std/") && name.split('_').any(|part| part.eq_ignore_ascii_case(word))
}

const ALIASES: &str = include_str!("search/alias.tsv");

fn expand(text: &str) -> Option<String> {
    let low = text.to_lowercase();
    let add: Vec<&str> = ALIASES
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .filter(|(k, _)| {
            if k.contains(' ') {
                low.contains(*k)
            } else {
                low.split(|c: char| !c.is_alphanumeric() && c != '_')
                    .any(|t| t == *k)
            }
        })
        .map(|(_, v)| v)
        .collect();
    (!add.is_empty()).then(|| add.join(" "))
}

pub(crate) fn limited(text: String, limit: Option<usize>) -> String {
    use arc_syntax::Lines as _;
    let Some(limit) = limit else {
        return text;
    };
    let total = text.lines().count();
    if total <= limit {
        return text;
    }
    let mut shown = String::new();
    for line in text.lines().take(limit) {
        shown.line(format_args!("{line}"));
    }
    shown.line(format_args!(
        "... {} more lines; leave out --limit to see them",
        total - limit
    ));
    shown
}

pub(crate) fn search(words: &[String]) -> Outcome {
    let text = words.join(" ");
    let text = text.trim();
    if text.is_empty() {
        return Ok((listed(), true));
    }
    let part = part_named(text);
    let named_part = part.is_some();
    if part.is_none()
        && let Some(text) = section(text)
    {
        return Ok((text.to_owned(), true));
    }
    let mut ranked = rank(text);
    if let Some(alt) = expand(text)
        && (!ranked.fits() || text.contains('_'))
    {
        let next = rank(&alt);
        if next.fits() || !next.lines.is_empty() {
            ranked = next;
        }
    }
    if let Some(name) = part.map(|name| format!("{name} {{")) {
        ranked.lines.sort_by_key(|line| !line.starts_with(&name));
    }
    if ranked
        .lines
        .first()
        .is_some_and(|line| line.starts_with("cad = "))
    {
        ranked.lines.sort_by_key(|line| !carries(line, text));
    }
    let mut terms = if ranked.code { Vec::new() } else { heard(text) };
    let plain = text.to_lowercase().replace('_', " ");
    let called = called(&plain);
    if let Some(term) = called {
        terms.retain(|one| one.name != term.name);
        terms.insert(0, term);
    }
    let named = called.is_some();
    let terms: Vec<String> = terms.iter().map(|term| meant(term, text)).collect();
    let head = if ranked.guessed.is_empty() {
        String::new()
    } else {
        let names = ranked.guessed.join("`, `");
        format!("nothing is called `{names}`; what comes nearest:\n")
    };
    if ranked.fits() && !(named && !ranked.exact) {
        let mut out = ranked.lines;
        if !ranked.unknown.is_empty() {
            let words = ranked.unknown.join("`, `");
            out.push(format!("nothing here says `{words}`\n"));
        }
        let joined = |first: &[String], then: &[String]| {
            let all = std::iter::once(&head).chain(first).chain(then);
            carded(all.cloned().collect())
        };
        let mut whole = joined(&out, &terms);
        if whole.len() > crate::show::brief::BUDGET && !terms.is_empty() && !named_part {
            whole = joined(&terms, &out);
        }
        return Ok((whole, true));
    }
    if !terms.is_empty() {
        let found = terms.into_iter().chain(ranked.lines);
        return Ok((carded(std::iter::once(head).chain(found).collect()), true));
    }
    let near = if ranked.lines.is_empty() {
        String::new()
    } else {
        format!("nearest:\n{}", ranked.lines.concat())
    };
    Ok((
        format!(
            "nothing fits `{text}`\n    fix: say it in other words, or run `arc search` to list everything\n{near}"
        ),
        true,
    ))
}

#[cfg(test)]
#[path = "search.test.rs"]
mod tests;
