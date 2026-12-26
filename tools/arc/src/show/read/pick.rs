use serde::Serialize;
use serde_json::{Map, Value};

use super::slice;

const WHY: [&str; 5] = ["formula", "file", "line", "origin", "rests"];
const KEYS: [&str; 3] = ["path", "part", "name"];
const SAID: [&str; 3] = ["text", "about", "kind"];

type Row = Map<String, Value>;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Format {
    #[default]
    Plain,
    Compact,
    Json,
    Toon,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Pick<'a> {
    pub(crate) fields: &'a [String],
    pub(crate) names: &'a [String],
    pub(crate) like: &'a [String],
    pub(crate) format: Format,
}

impl Pick<'_> {
    pub(crate) fn why(&self) -> bool {
        self.fields
            .iter()
            .any(|field| WHY.contains(&field.as_str()))
    }

    pub(crate) fn prose_asked(&self, fact_name: &str) -> bool {
        self.names.iter().any(|one| one == fact_name)
            || slice::match_terms(self.like)
                .iter()
                .any(|term| term == fact_name || term.rsplit('.').next() == Some(fact_name))
    }

    pub(crate) fn kept(&self, row: &Row) -> bool {
        if lost(row) {
            return true;
        }
        self.named(row) && self.alike(row)
    }

    fn named(&self, row: &Row) -> bool {
        if self.names.is_empty() {
            return true;
        }
        let mut named = ["name", "part"]
            .iter()
            .filter_map(|key| row.get(*key)?.as_str());
        named.any(|name| self.names.iter().any(|one| one == name))
    }

    fn alike(&self, row: &Row) -> bool {
        if self.like.is_empty() {
            return true;
        }
        let said = SAID.iter().chain(&["path", "part", "name", "value"]);
        let mut texts = said
            .filter_map(|key| row.get(*key))
            .map(|value| match value {
                Value::String(text) => text.to_lowercase(),
                other => other.to_string().to_lowercase(),
            });
        let words = slice::match_terms(self.like);
        texts.any(|text| words.iter().any(|word| text.contains(word.as_str())))
    }

    fn cut(&self, row: Row) -> Row {
        if self.fields.is_empty() || lost(&row) {
            return row;
        }
        let picked = self.fields.iter().filter_map(|field| {
            let value = row.get(field)?;
            Some((field.clone(), value.clone()))
        });
        picked.collect()
    }
}

fn lost(row: &Row) -> bool {
    row.contains_key("problem")
}

fn cell(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(text)) => text.clone(),
        Some(other) => other.to_string(),
    }
}

fn first<'r>(row: &'r Row, keys: &[&str]) -> Option<&'r Value> {
    keys.iter().find_map(|key| row.get(*key))
}

fn line(row: &Row, pick: Pick<'_>) -> String {
    if lost(row) {
        let (problem, fix) = (cell(row.get("problem")), cell(row.get("fix")));
        return format!("{problem}\n    fix: {fix}\n");
    }
    if pick.fields.is_empty() {
        let key = cell(first(row, &KEYS));
        if pick.format == Format::Compact {
            let val = cell(first(row, &["text", "about", "kind"]));
            let clean: String = val.split_whitespace().collect::<Vec<_>>().join(" ");
            return format!("{key}={clean}\n");
        }
        return format!("{key} = {}\n", cell(first(row, &SAID)));
    }
    if pick.format == Format::Compact {
        let pairs: Vec<String> = pick
            .fields
            .iter()
            .map(|field| {
                let val = cell(row.get(field));
                let clean: String = val.split_whitespace().collect::<Vec<_>>().join(" ");
                format!("{field}={clean}")
            })
            .collect();
        return format!("{}\n", pairs.join(" "));
    }
    let cells: Vec<String> = pick
        .fields
        .iter()
        .map(|field| cell(row.get(field)))
        .collect();
    format!("{}\n", cells.join("\t"))
}

fn unknown(rows: &[Row], pick: Pick<'_>) -> Option<Row> {
    let real: Vec<&Row> = rows.iter().filter(|row| !lost(row)).collect();
    let first = real.first()?;
    let absent: Vec<&str> = pick
        .fields
        .iter()
        .filter(|field| !real.iter().any(|row| row.contains_key(field.as_str())))
        .map(String::as_str)
        .collect();
    if absent.is_empty() {
        return None;
    }
    let has: Vec<&str> = first.keys().map(String::as_str).collect();
    let mut row = Row::new();
    let problem = format!("no row has `{}`", absent.join("`, `"));
    row.insert("problem".to_owned(), Value::String(problem));
    let fix = format!("rows have {}", has.join(", "));
    row.insert("fix".to_owned(), Value::String(fix));
    Some(row)
}

fn unnamed(pick: Pick<'_>) -> Row {
    let mut row = Row::new();
    let problem = format!(
        "nothing under the paths asked is called `{}`",
        pick.names.join("`, `")
    );
    row.insert("problem".to_owned(), Value::String(problem));
    let fix = "`arc read FILE PATH --json` lists every name under PATH";
    row.insert("fix".to_owned(), Value::String(fix.to_owned()));
    row
}

fn unlike(pick: Pick<'_>) -> Row {
    let mut row = Row::new();
    let problem = format!("no row says `{}`", pick.like.join("`, `"));
    row.insert("problem".to_owned(), Value::String(problem));
    let fix = "the match is by part of the text, any case (use `a|b` for OR); drop --match to see every row";
    row.insert("fix".to_owned(), Value::String(fix.to_owned()));
    row
}

pub(crate) fn listed<T: Serialize>(rows: &[T], pick: Pick<'_>) -> Result<(String, bool), String> {
    let mut found: Vec<Row> = Vec::new();
    for row in rows {
        let value = serde_json::to_value(row).map_err(|err| format!("{err}\n"))?;
        if let Value::Object(row) = value
            && pick.kept(&row)
        {
            found.push(row);
        }
    }
    let answered = found.iter().any(|row| !lost(row));
    if !answered && !pick.names.is_empty() {
        found.push(unnamed(pick));
    }
    if !answered && !pick.like.is_empty() {
        found.push(unlike(pick));
    }
    found.extend(unknown(&found, pick));
    let found: Vec<Row> = found.into_iter().map(|row| pick.cut(row)).collect();
    match pick.format {
        Format::Plain | Format::Compact => {
            let text: String = found.iter().map(|row| line(row, pick)).collect();
            Ok((text, answered || rows.is_empty()))
        }
        Format::Toon => Ok((slice::toon(&found), answered || rows.is_empty())),
        Format::Json => {
            let lines: Result<Vec<String>, _> = found.iter().map(serde_json::to_string).collect();
            let lines = lines.map_err(|err| format!("{err}\n"))?;
            let text = if lines.is_empty() {
                "[]\n".to_owned()
            } else {
                format!("[\n{}\n]\n", lines.join(",\n"))
            };
            Ok((text, answered || rows.is_empty()))
        }
    }
}

#[cfg(test)]
#[path = "pick.test.rs"]
mod tests;
