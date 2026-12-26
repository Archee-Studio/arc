use arc_syntax::Lines as _;
use clap::Args as Group;
use serde_json::{Map, Value};

use crate::help::card;
use crate::lift;
use crate::show::read;

#[derive(Group)]
pub(crate) struct FilterArgs {
    #[arg(
        long,
        value_delimiter = ',',
        value_name = "KEYS",
        conflicts_with_all = ["since", "source", "out"],
        help = "Keep only these keys of each row, in this order: path,name,value,unit,text, with formula,file,line,origin,rests from --why; of a library file part,about,in,has,gives; without --json one tab-separated line per row"
    )]
    pub(crate) fields: Vec<String>,
    #[arg(
        long = "name",
        value_delimiter = ',',
        value_name = "NAMES",
        conflicts_with_all = ["since", "source", "out"],
        help = "Keep only the values with these names, at any depth under the paths: --name life,load,mass"
    )]
    pub(crate) names: Vec<String>,
    #[arg(
        long,
        alias = "match",
        value_delimiter = ',',
        value_name = "WORDS",
        conflicts_with_all = ["since", "out"],
        help = "Keep only rows or source lines holding one of these words, any case"
    )]
    pub(crate) like: Vec<String>,
    #[arg(
        long,
        value_name = "START:END",
        conflicts_with = "since",
        help = "Keep 1-indexed inclusive lines START:END (e.g. 1:80)"
    )]
    pub(crate) lines: Option<String>,
    #[arg(
        long,
        conflicts_with_all = ["since", "json", "source", "out", "compact"],
        help = "Print compact tabular TOON rows"
    )]
    pub(crate) toon: bool,
    #[arg(
        long,
        conflicts_with_all = ["since", "json", "source", "out", "toon"],
        help = "Compact one-line `path=value` rows that fit inline without spilling"
    )]
    pub(crate) compact: bool,
}

impl FilterArgs {
    pub(crate) fn any_filter(&self) -> bool {
        self.toon
            || self.compact
            || !self.fields.is_empty()
            || !self.names.is_empty()
            || !self.like.is_empty()
    }

    pub(crate) fn format(&self) -> read::Format {
        if self.toon {
            read::Format::Toon
        } else if self.compact {
            read::Format::Compact
        } else {
            read::Format::Plain
        }
    }
}

pub(crate) enum Fail {
    Told(String),
    Json(String),
}

pub(crate) fn parse_lines(spec: &str) -> Result<(usize, usize), String> {
    let bad = || {
        format!(
            "invalid --lines `{spec}`\n    fix: pass a 1-indexed inclusive range like --lines 1:80\n"
        )
    };
    let Some((left, right)) = spec
        .split_once(':')
        .or_else(|| spec.split_once(','))
        .or_else(|| {
            spec.split_once('-')
                .filter(|(l, r)| !l.trim().is_empty() && !r.trim().is_empty())
        })
    else {
        return Err(bad());
    };
    let start = if left.trim().is_empty() {
        1
    } else {
        left.trim().parse::<usize>().map_err(|err| {
            format!(
                "invalid --lines `{spec}` ({err})\n    fix: pass a 1-indexed inclusive range like --lines 1:80\n"
            )
        })?
    };
    let end = if right.trim().is_empty() {
        usize::MAX
    } else {
        right.trim().parse::<usize>().map_err(|err| {
            format!(
                "invalid --lines `{spec}` ({err})\n    fix: pass a 1-indexed inclusive range like --lines 1:80\n"
            )
        })?
    };
    if start == 0 || end < start {
        return Err(bad());
    }
    Ok((start, end))
}

pub(crate) fn slice_lines(text: &str, spec: &str) -> Result<String, String> {
    let (start, end) = parse_lines(spec)?;
    let lines: Vec<&str> = text.lines().collect();
    if !lines.is_empty() && start > lines.len() {
        return Err(format!(
            "--lines {start}:{end} is past end of output ({} lines)\n    fix: pass --lines 1:{}\n",
            lines.len(),
            lines.len()
        ));
    }
    let mut out = String::new();
    for (idx, line) in lines.into_iter().enumerate() {
        let num = idx + 1;
        if num >= start && num <= end {
            out.line(format_args!("{line}"));
        }
    }
    Ok(out)
}

fn declared_symbols(text: &str) -> Vec<&str> {
    let mut found = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim_start();
        let rest = trimmed
            .strip_prefix("part ")
            .or_else(|| trimmed.strip_prefix("table "));
        let Some(rest) = rest else {
            continue;
        };
        let name = rest
            .trim_start()
            .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .next()
            .unwrap_or("");
        if !name.is_empty() && !found.contains(&name) {
            found.push(name);
            if found.len() >= 5 {
                break;
            }
        }
    }
    found
}

pub(crate) fn match_terms(like: &[String]) -> Vec<String> {
    like.iter()
        .flat_map(|item| item.split('|'))
        .map(|part| part.trim().to_lowercase())
        .filter(|part| !part.is_empty())
        .collect()
}

pub(crate) fn filter_source(
    text: &str,
    offset: usize,
    spec: Option<&str>,
    like: &[String],
) -> Result<String, String> {
    let range = match spec {
        Some(spec) => Some(parse_lines(spec)?),
        None => None,
    };
    let words = match_terms(like);
    if range.is_none() && words.is_empty() {
        return Ok(text.to_owned());
    }
    let lines: Vec<&str> = text.lines().collect();
    if let Some((start, end)) = range
        && !lines.is_empty()
        && start > lines.len()
    {
        return Err(format!(
            "--lines {start}:{end} is past end of file ({} lines)\n    fix: pass --lines 1:{}\n",
            lines.len(),
            lines.len()
        ));
    }
    let mut out = String::new();
    for (idx, line) in lines.into_iter().enumerate() {
        let rel = idx + 1;
        if let Some((start, end)) = range
            && (rel < start || rel > end)
        {
            continue;
        }
        if words.is_empty() {
            out.line(format_args!("{line}"));
            continue;
        }
        let lower = line.to_lowercase();
        if words.iter().any(|word| lower.contains(word.as_str())) {
            out.line(format_args!("{}: {line}", offset + idx));
        }
    }
    if !words.is_empty() && out.is_empty() {
        let symbols = declared_symbols(text);
        let hint = if symbols.is_empty() {
            "fix: try a shorter word or drop --like".to_owned()
        } else {
            format!(
                "fix: try a shorter word or drop --like; available parts/tables: {}",
                symbols.join(", ")
            )
        };
        return Err(format!(
            "no line matched `{}`\n    {hint}\n",
            like.join("`, `")
        ));
    }
    Ok(out)
}

fn plain(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(text)) => text.clone(),
        Some(other) => other.to_string(),
    }
}

fn toon_cell(value: Option<&Value>) -> String {
    let raw = match value {
        None | Some(Value::Null) => return String::new(),
        Some(Value::String(text)) => text.clone(),
        Some(Value::Bool(flag)) => return flag.to_string(),
        Some(Value::Number(num)) => return num.to_string(),
        Some(other) => other.to_string(),
    };
    let needs_quote = raw.is_empty()
        || raw.trim().len() != raw.len()
        || raw.contains([',', '\n', '\r', '\t', '"', ':']);
    if !needs_quote {
        return raw;
    }
    let escaped = raw
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\r', "\\r");
    format!("\"{escaped}\"")
}

pub(crate) fn toon(found: &[Map<String, Value>]) -> String {
    let mut out = String::new();
    let real: Vec<&Map<String, Value>> = found
        .iter()
        .filter(|row| !row.contains_key("problem"))
        .collect();
    if !real.is_empty() {
        let mut cols: Vec<&str> = Vec::new();
        for row in &real {
            for key in row.keys() {
                if !cols.contains(&key.as_str()) {
                    cols.push(key.as_str());
                }
            }
        }
        out.line(format_args!("[{}]{{{}}}:", real.len(), cols.join(",")));
        for row in &real {
            let cells: Vec<String> = cols.iter().map(|key| toon_cell(row.get(*key))).collect();
            out.line(format_args!("  {}", cells.join(",")));
        }
    }
    for row in found.iter().filter(|row| row.contains_key("problem")) {
        let problem = plain(row.get("problem"));
        let fix = plain(row.get("fix"));
        out.line(format_args!("{problem}\n    fix: {fix}"));
    }
    out
}

pub(crate) fn query(
    file: &str,
    paths: &[String],
    wish: read::Wish,
    pick: read::Pick<'_>,
    params: Option<&str>,
) -> Result<(String, bool), Fail> {
    let is_json = pick.format == read::Format::Json;
    let done = if file == "std" || card::library(file) {
        card::told(file, paths, pick).map_err(Fail::Told)?
    } else if lift::drawn(file) {
        lift::told(file, paths, pick).map_err(Fail::Told)?
    } else {
        match read::rows(file, paths, wish, pick, params) {
            Ok(done) => done,
            Err(broken) if is_json => {
                return Err(Fail::Json(broken.row(file).map_err(Fail::Told)?));
            }
            Err(broken) => return Err(Fail::Told(broken.shown())),
        }
    };
    if done.1 {
        Ok((done.0, true))
    } else if is_json {
        Err(Fail::Json(done.0))
    } else {
        Err(Fail::Told(done.0))
    }
}

#[cfg(test)]
#[path = "slice.test.rs"]
mod tests;
