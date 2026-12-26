use std::sync::LazyLock;

use arc_syntax::Lines as _;
use serde::{Deserialize, Serialize};

use crate::Outcome;

#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub(super) struct Hit {
    name: String,
    form: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    place: Option<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    note: String,
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct Idiom {
    pub(super) name: String,
    pub(super) summary: String,
    pub(super) code: String,
}

pub(super) static IDIOMS: LazyLock<Vec<Idiom>> =
    LazyLock::new(|| serde_json::from_str(include_str!("idioms.json")).unwrap_or_default());

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum IdiomFormat {
    Text,
    Json,
}

pub(crate) fn idiom(topic: &str, format: IdiomFormat) -> Outcome {
    let key = topic.trim();
    if key.is_empty() {
        if format == IdiomFormat::Json {
            let rows: Vec<serde_json::Value> = IDIOMS
                .iter()
                .map(|i| {
                    serde_json::json!({
                        "name": i.name,
                        "summary": i.summary,
                    })
                })
                .collect();
            let text = serde_json::to_string_pretty(&rows).map_err(|err| format!("{err}\n"))?;
            return Ok((format!("{text}\n"), true));
        }
        let mut out = String::new();
        for item in IDIOMS.iter() {
            out.line(format_args!("{} — {}", item.name, item.summary));
        }
        out.line(format_args!("next: `arc search --idiom TOPIC`"));
        return Ok((out, true));
    }
    let Some(found) = IDIOMS.iter().find(|i| i.name == key) else {
        let names: Vec<&str> = IDIOMS.iter().map(|i| i.name.as_str()).collect();
        return Err(format!(
            "unknown idiom `{key}`\n    fix: choose one of {}\n",
            names.join(", ")
        ));
    };
    if format == IdiomFormat::Json {
        let val = serde_json::json!({
            "name": found.name,
            "summary": found.summary,
            "code": found.code,
        });
        let text = serde_json::to_string_pretty(&val).map_err(|err| format!("{err}\n"))?;
        return Ok((format!("{text}\n"), true));
    }
    Ok((
        format!(
            "# {} — {}\n\n```arcl\n{}```\n",
            found.name, found.summary, found.code
        ),
        true,
    ))
}

fn head(line: &str) -> Hit {
    let (form, place) = match line.rsplit_once("  [") {
        Some((form, rest)) if rest.ends_with(']') => {
            (form.trim_end(), Some(rest.trim_end_matches(']').to_owned()))
        }
        _ => (line.trim_end(), None),
    };
    let name = form
        .split(|c: char| c.is_whitespace() || "{(".contains(c))
        .next()
        .unwrap_or("");
    Hit {
        name: name.to_owned(),
        form: form.to_owned(),
        place,
        note: String::new(),
    }
}

pub(super) fn hits(text: &str) -> Vec<Hit> {
    let mut out: Vec<Hit> = Vec::new();
    for line in text.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let indented = line.starts_with(char::is_whitespace);
        match out.last_mut() {
            Some(last) if indented => {
                if !last.note.is_empty() {
                    last.note.push('\n');
                }
                last.note.push_str(line.trim());
            }
            _ => out.push(head(line)),
        }
    }
    out
}

pub(crate) fn json(text: &str) -> Result<String, String> {
    let rows: Result<Vec<String>, _> = hits(text).iter().map(serde_json::to_string).collect();
    let rows = rows.map_err(|err| format!("{err}\n"))?;
    if rows.is_empty() {
        return Ok("[]\n".to_owned());
    }
    Ok(format!("[\n{}\n]\n", rows.join(",\n")))
}

#[cfg(test)]
#[path = "search.test.rs"]
mod tests;
