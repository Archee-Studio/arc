use std::collections::BTreeMap;

use acadrust::entities::EntityType;
use acadrust::{CadDocument, Handle};
use arc_drawing::{Hold, spaces};

use super::balloon::write;

const NAMED: [&str; 11] = [
    "part",
    "parts",
    "item",
    "items",
    "pos",
    "pos.",
    "position",
    "detail",
    "balloon",
    "chi ti\u{1ebf}t",
    "v\u{1ecb} tr\u{ed}",
];
const JOINS: [&str; 6] = ["and", "or", "&", "v\u{e0}", "to", "ho\u{1eb7}c"];
const BETWEEN: [&str; 3] = ["no.", "no", "number"];

fn named(head: &str) -> bool {
    let head = head.trim_end().to_lowercase();
    let head = BETWEEN
        .iter()
        .find_map(|word| {
            let rest = head.strip_suffix(word)?;
            rest.ends_with([' ', '.'])
                .then(|| rest.trim_end().to_owned())
        })
        .unwrap_or(head);
    NAMED.iter().any(|word| {
        head.strip_suffix(word)
            .is_some_and(|rest| !rest.ends_with(char::is_alphabetic))
    })
}

fn linked(between: &str) -> bool {
    let between = between.trim();
    between == "," || JOINS.contains(&between.trim_start_matches(',').trim())
}

pub(in crate::change) fn swapped(text: &str, new: &BTreeMap<usize, usize>) -> Option<String> {
    let mut out = String::new();
    let (mut done, mut running) = (0, false);
    let mut at = 0;
    while let Some(start) = text.get(at..).and_then(|rest| {
        let found = rest.find(|c: char| c.is_ascii_digit())?;
        Some(at + found)
    }) {
        let rest = text.get(start..).unwrap_or("");
        let long = rest
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(rest.len());
        let end = start + long;
        let between = text.get(at..start).unwrap_or("");
        let after = text.get(end..).unwrap_or("");
        let whole = !after.starts_with(|c: char| c.is_alphanumeric() || "/%\u{b0}-".contains(c))
            && !after
                .strip_prefix(['.', ',', ':'])
                .is_some_and(|own| own.starts_with(|c: char| c.is_ascii_digit()))
            && !["of ", "mm", "x ", "pcs"]
                .iter()
                .any(|word| after.trim_start().starts_with(word));
        running = whole && (named(text.get(..start).unwrap_or("")) || running && linked(between));
        let number = rest.get(..long).and_then(|own| own.parse::<usize>().ok());
        if running && let Some(to) = number.and_then(|own| new.get(&own)) {
            out.push_str(text.get(done..start).unwrap_or(""));
            out.push_str(&to.to_string());
            done = end;
        }
        at = end;
    }
    out.push_str(text.get(done..).unwrap_or(""));
    (out != text).then_some(out)
}

pub(in crate::change) fn renumber(
    doc: &mut CadDocument,
    new: &BTreeMap<usize, usize>,
) -> Vec<String> {
    let spaces = spaces(doc);
    let mut found: Vec<(Hold, String, String)> = Vec::new();
    let mut look = |hold: Hold, text: &str| {
        if let Some(now) = swapped(text, new) {
            found.push((hold, text.to_owned(), now));
        }
    };
    for entity in doc.entities() {
        let handle: Handle = entity.common().handle;
        if !spaces.contains(&entity.common().owner_handle) {
            continue;
        }
        match entity {
            EntityType::Text(own) => look(Hold::Text(handle), &own.value),
            EntityType::MText(own) => look(Hold::Text(handle), &own.value),
            EntityType::MultiLeader(own) if own.context.has_text_contents => {
                look(Hold::Callout(handle), &own.context.text_string);
            }
            EntityType::Insert(own) => {
                for (at, held) in own.attributes.iter().enumerate() {
                    look(Hold::Field(handle, at), &held.value);
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    for (hold, old, now) in found {
        let (was, is) = (
            crate::change::facts::bare(&old),
            crate::change::facts::bare(&now),
        );
        out.push(match write(doc, hold, &now) {
            Ok(()) => format!("note changed: \"{was}\" -> \"{is}\""),
            Err(why) => format!("note \"{was}\" still has the old number: {why}"),
        });
    }
    out
}

#[cfg(test)]
#[path = "note.test.rs"]
mod tests;
