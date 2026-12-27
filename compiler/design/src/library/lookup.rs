use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use arc_syntax::{ExprKind, File, Member};

use super::Shelf;
use crate::kind::kind;
use crate::share::share;

pub(crate) fn shelved(part: &str) -> Vec<&'static str> {
    static INDEX: OnceLock<HashMap<&'static str, Vec<&'static str>>> = OnceLock::new();
    let index = INDEX.get_or_init(|| {
        let mut map: HashMap<&'static str, Vec<&'static str>> = HashMap::new();
        for (file, text) in &share().parts {
            let Some(stem) = file.strip_suffix(".arcl") else {
                continue;
            };
            let mut rest = *text;
            while let Some(pos) = rest.find("\npart ") {
                let after = &rest[pos + 6..];
                if let Some((name, tail)) = after.split_once(" {") {
                    if !name.is_empty()
                        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                    {
                        let entry = map.entry(name).or_default();
                        if !entry.contains(&stem) {
                            entry.push(stem);
                        }
                    }
                    rest = tail;
                } else {
                    rest = after;
                }
            }
        }
        map
    });
    index.get(part).cloned().unwrap_or_default()
}

pub(super) fn wanted(
    file: &File,
    sees: &HashMap<Box<str>, (usize, usize)>,
) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut considered = HashSet::new();
    for part in &file.parts {
        let locals = OnceCell::new();
        let local = |word: &str| {
            locals
                .get_or_init(|| {
                    part.members
                        .iter()
                        .filter_map(Member::name)
                        .map(|name| name.text.as_str())
                        .collect::<HashSet<_>>()
                })
                .contains(word)
        };

        for member in &part.members {
            let Member::Set(field) = member else { continue };
            let name = match &field.value.kind {
                ExprKind::Record { of: Some(of), .. } | ExprKind::Spread { of: Some(of), .. } => {
                    &of.text
                }
                ExprKind::Path(path) => match path.names.as_slice() {
                    [only] if only.text == field.name.text || !local(&only.text) => &only.text,
                    _ => continue,
                },
                _ => continue,
            };
            let met = sees.contains_key(name.as_str()) || !considered.insert(name.as_str());
            if met || kind(name).is_some() {
                continue;
            }
            if let [only] = shelved(name).as_slice() {
                out.push((name.clone(), format!("std/{only}.arcl")));
            }
        }
    }
    out
}

pub fn beside(file: &str, name: &str) -> String {
    if name.starts_with("std/") {
        return format!("{name}.arcl");
    }
    let folder = file
        .rfind(['/', '\\'])
        .and_then(|at| file.get(..=at))
        .unwrap_or("")
        .replace('\\', "/");
    let mut steps: Vec<&str> = Vec::new();
    let joined = format!("{folder}{name}.arcl");
    for step in joined.split('/') {
        match step {
            "." => {}
            ".." if steps.last().is_some_and(|last| !["", ".."].contains(last)) => {
                steps.pop();
            }
            step => steps.push(step),
        }
    }
    steps.join("/")
}

pub(super) fn moved_to(file: &str, asked: &str, shelf: Shelf<'_>) -> Option<String> {
    if !asked.starts_with('.') {
        return None;
    }
    let name = asked.rsplit('/').next()?;
    ["./", "../"]
        .iter()
        .flat_map(|up| ["", "calc/", "parts/"].map(|folder| format!("{up}{folder}{name}")))
        .find(|near| {
            near != asked && beside(file, near) != file && shelf(&beside(file, near)).is_some()
        })
}
