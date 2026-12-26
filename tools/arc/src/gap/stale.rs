use arc_cad::{Found, found, named};
use arc_design::{Design, Library, Node, Quantity, Value};
use arc_syntax::{Dims, unit};

use crate::ask::note::Note;

const MOST: usize = 8;
const NEAR: f64 = 0.02;
const WIDE: f64 = 0.5;
const READ: [&str; 5] = ["notes", "tables", "title", "dims", "marks"];
const SAID: [&str; 8] = [
    "text", "say", "lines", "rows", "split", "title", "name", "note",
];
const STEPS: [&str; 5] = ["to", "-", "\u{2013}", "\u{f7}", "~"];
const BOUNDS: [&str; 8] = [
    "under", "over", "least", "most", "than", "min", "max", "within",
];
const FIX: &str = "write the value itself and it follows the design: \"Output speed \" + speed, or `speed` alone in a cell";

struct Known {
    path: String,
    value: Quantity,
    top: bool,
}

fn values(path: &str, value: &Value, out: &mut Vec<(String, Quantity)>) {
    match value {
        Value::Number(quantity) => out.push((path.to_owned(), quantity.clone())),
        Value::List(items) => items.iter().for_each(|item| values(path, item, out)),
        Value::Record(fields) => {
            for (name, value) in fields {
                values(&format!("{path}.{name}"), value, out);
            }
        }
        _ => {}
    }
}

fn known(root: &Node) -> Vec<Known> {
    let mut out = Vec::new();
    for node in root.walk() {
        let top = node.path == root.path;
        let mut found = Vec::new();
        for fact in node.facts.iter().filter(|fact| fact.name != "cad") {
            let path = format!("{}.{}", node.path, fact.name);
            let path = path
                .strip_prefix(&format!("{}.", root.path))
                .unwrap_or(&path);
            values(path, &fact.value, &mut found);
        }
        out.extend(
            found
                .into_iter()
                .map(|(path, value)| Known { path, value, top }),
        );
    }
    out
}

fn headed(cells: &[Value]) -> Option<&str> {
    cells.iter().filter_map(Value::text).find_map(|text| {
        let last = text.rsplit([',', '(', '[']).next()?;
        let word = last.trim().trim_end_matches([')', ']']);
        named(word).map(|_| word)
    })
}

fn row(cells: &[Value], out: &mut Vec<String>) {
    let unit = headed(cells);
    for cell in cells {
        match (cell, unit) {
            (Value::Number(number), Some(unit)) if number.dims == [0; 5] => {
                out.push(format!("{number} {unit}"));
            }
            (Value::Text(text), Some(unit)) if text.replace(',', ".").parse::<f64>().is_ok() => {
                out.push(format!("{text} {unit}"));
            }
            (cell, _) => texts(cell, out),
        }
    }
}

fn texts(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::Text(text) => out.push(text.clone()),
        Value::List(items) => row(items, out),
        Value::Record(fields) => {
            let said = fields
                .iter()
                .filter(|(name, _)| SAID.contains(&name.as_str()));
            said.for_each(|(_, value)| texts(value, out));
        }
        _ => {}
    }
}

fn bounded(text: &str, number: &str) -> bool {
    let words: Vec<&str> = text.split_whitespace().collect();
    let Some(at) = words.iter().position(|word| word.contains(number)) else {
        return false;
    };
    let beside = [at.checked_sub(1), at.checked_add(1), at.checked_add(2)];
    let beside = beside.into_iter().flatten().filter_map(|at| words.get(at));
    let mut beside = beside.map(|word| word.trim_matches(['(', ')', ',', '.']));
    let before = at.checked_sub(1).and_then(|at| words.get(at));
    let coded = before.is_some_and(|word| {
        word.len() > 1 && word.chars().all(|c| c.is_uppercase() || c.is_ascii_digit())
    });
    coded || beside.any(|word| STEPS.contains(&word) || BOUNDS.contains(&word))
}

fn typed(files: &Library, number: &str) -> bool {
    let own = files
        .files
        .iter()
        .filter(|file| !file.source.name.starts_with("std/"));
    own.flat_map(|file| {
        file.source
            .text
            .split(|c: char| !(c.is_ascii_digit() || ".,".contains(c)))
    })
    .any(|word| word.trim_matches(['.', ',']) == number)
}

fn step(number: &str) -> f64 {
    let places = number
        .rsplit_once(['.', ','])
        .map_or(0, |(_, part)| part.len());
    0.505 * 0.1_f64.powi(i32::try_from(places).unwrap_or(0))
}

fn round(number: &str) -> bool {
    let digits = number.trim_matches(['0', '.', ',']);
    digits.chars().filter(char::is_ascii_digit).count() < 2
}

fn near<'k>(one: &Found, all: &'k [Known]) -> Option<&'k Known> {
    let own = one.unit.as_ref()?;
    let length = own.dims == unit("mm")?.dims;
    let power = own.dims == unit("kW")?.dims;
    let wide = if power { WIDE } else { NEAR };
    let step = step(&one.number);
    let values = one.values();
    let like = |dims: Dims| dims == own.dims;
    let shown = |known: &Known| known.value.base / own.factor;
    let same = |known: &Known| {
        let plain = known.value.dims == [0; 5];
        let held = if plain {
            known.value.base
        } else {
            shown(known)
        };
        let met = values.iter().any(|value| (value - held).abs() <= step);
        (plain || like(known.value.dims)) && met
    };
    if all.iter().any(same) || (!power && round(&one.number)) {
        return None;
    }
    let off = |known: &Known| {
        let held = shown(known);
        let off = values.iter().map(|value| (value / held - 1.0).abs());
        off.fold(f64::MAX, f64::min)
    };
    let close = all.iter().filter(|known| {
        like(known.value.dims) && (known.top || !length) && known.value.base != 0.0
    });
    let close = close.filter(|known| off(known) <= wide);
    close.min_by(|a, b| {
        let deep = |known: &Known| known.path.matches('.').count();
        off(a)
            .total_cmp(&off(b))
            .then_with(|| deep(a).cmp(&deep(b)))
    })
}

pub(crate) fn stale(design: &Design, files: &Library) -> Vec<Note> {
    let all = known(&design.root);
    let mut out: Vec<Note> = Vec::new();
    for node in design.root.walk() {
        let Some(fact) = node.facts.iter().find(|fact| fact.name == "cad") else {
            continue;
        };
        if fact.file.starts_with("std/") {
            continue;
        }
        let mut said = Vec::new();
        for value in READ.iter().filter_map(|name| fact.value.field(name)) {
            texts(value, &mut said);
        }
        for text in said {
            for one in found(&text).iter().filter(|one| typed(files, &one.number)) {
                let Some(known) = near(one, &all).filter(|_| !bounded(&text, &one.number)) else {
                    continue;
                };
                let message = format!(
                    "`{} {}` on the sheet is typed by hand, but `{}` is {}",
                    one.number, one.word, known.path, known.value
                );
                if out.iter().any(|note| note.message == message) {
                    continue;
                }
                out.push(Note {
                    file: fact.file.clone(),
                    line: fact.line,
                    at: format!("{}.cad", node.path),
                    message,
                    fix: FIX,
                });
            }
        }
    }
    out.truncate(MOST);
    out
}
