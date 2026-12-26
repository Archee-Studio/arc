use arc_design::{about, share};
use arc_syntax::Lines as _;
use arc_syntax::{Member, Part, Source, nearest_within, parse};

use super::Shelf;
use super::Size;
use super::first;
use super::library;
use super::made;
use super::opened;
use super::shelves;
use crate::Outcome;

const LIMIT: usize = 4096;
const WIDE: usize = 104;
const MAX_LINES: usize = 20;

const CONTRAST: &str = include_str!("contrast.txt");

const GRAMMAR: &str = "\
Grammar:
arc 0.1.0
part p {
  in x: length; in y = 10 mm; let t = y / 2
  b = block { length, width, height }
  join h in b.top { left, right, front, back, pitch, count, centred }
  check a > b, \"why\"
  cad = { standard = \"ISO\", general = \"ISO 2768-mK\", roughness = \"Ra 6.3\", views = [\"front\", \"top\", \"left\"] }
}
spec.arql: need N1 { must = \"...\"; given_by = \"person\"; verified_by = \"rule\"; rule = \"r\" }
";

fn module_item(module: &str, parts: &[Part], cap: usize) -> String {
    let all: Vec<&str> = parts.iter().map(|part| part.name.text.as_str()).collect();
    let pub_parts: Vec<&str> = all
        .iter()
        .copied()
        .filter(|name| !name.ends_with("_size"))
        .collect();
    let shown_pool = if pub_parts.is_empty() {
        &all
    } else {
        &pub_parts
    };
    if cap == 0 || shown_pool == &[module] {
        return module.to_owned();
    }
    let head: Vec<&str> = shown_pool.iter().copied().take(cap).collect();
    let rest = shown_pool.len().saturating_sub(head.len());
    if rest > 0 {
        format!("{module}({}+{rest})", head.join(","))
    } else {
        format!("{module}({})", head.join(","))
    }
}

fn wrapped(items: &[String], out: &mut String) {
    let mut len = 0;
    for item in items {
        let next = if len == 0 {
            item.len()
        } else {
            len + 1 + item.len()
        };
        if len > 0 && next > WIDE {
            out.push('\n');
            len = 0;
        } else if len > 0 {
            out.push(' ');
            len += 1;
        }
        out.push_str(item);
        len += item.len();
    }
    if len > 0 {
        out.push('\n');
    }
}

fn std_index(cap: usize) -> String {
    let mut items = Vec::new();
    for &(file, text) in &share().parts {
        let module = file.strip_suffix(".arcl").unwrap_or(file);
        let source = Source::new(format!("std/{file}"), text);
        let (parsed, _) = parse(&source);
        if parsed.parts.is_empty() {
            continue;
        }
        items.push(module_item(module, &parsed.parts, cap));
    }
    let mut out = String::new();
    wrapped(&items, &mut out);
    out
}

pub(crate) fn overview() -> String {
    let head = format!("{CONTRAST}\n{GRAMMAR}\nstd:\n");
    let foot = "card: `arc read std --card PART` (<=20 lines); start: `arc init --kind <k>`\n";
    for cap in [3, 2, 1, 0] {
        let body = std_index(cap);
        let total = head.len() + body.len() + foot.len();
        if total <= LIMIT {
            return format!("{head}{body}{foot}");
        }
    }
    let room = LIMIT.saturating_sub(head.len() + foot.len() + 1);
    let body = std_index(0);
    let cut = body
        .get(..room)
        .and_then(|s| s.rfind([' ', '\n']))
        .unwrap_or(room);
    format!("{head}{}\n{foot}", body.get(..cut).unwrap_or(""))
}

fn short_about(part: &Part) -> String {
    let text = first(about(part));
    if text.len() <= 72 {
        return text.to_owned();
    }
    text.get(..72)
        .and_then(|s| s.rsplit_once(' '))
        .map_or_else(|| text.to_owned(), |(left, _)| format!("{left}..."))
}

fn example_args(part: &Part) -> String {
    let mut pairs = Vec::new();
    for member in &part.members {
        let Member::In(input) = member else {
            continue;
        };
        if input.value.is_some() {
            continue;
        }
        let sample = match input.kind.as_ref().map(|k| k.text.as_str()) {
            Some("length") => "10 mm",
            Some("angle") => "0 deg",
            Some("force") => "100 N",
            Some("torque") => "10 Nm",
            Some("power") => "1 kW",
            Some("speed") => "1000 rpm",
            Some("time") => "1000 h",
            Some("mass") => "1 kg",
            Some("text") => "\"ISO\"",
            Some("flag") => "true",
            _ => "1",
        };
        pairs.push(format!("{} = {sample}", input.name.text));
        if pairs.len() >= 4 {
            break;
        }
    }
    pairs.join(", ")
}

fn one_card(shelf: &Shelf, part: &Part) -> String {
    let mut lines: Vec<String> = Vec::new();
    let told = short_about(part);
    let gap = if told.is_empty() { "" } else { " — " };
    lines.push(format!("{} ({}){gap}{told}", part.name.text, shelf.place));
    let inputs = shelf.inputs(part, Size::Short);
    if !inputs.is_empty() {
        let joined = inputs.join("; ");
        let shown = if joined.len() <= 140 {
            joined
        } else {
            let mut take = Vec::new();
            let mut used = 0;
            for item in &inputs {
                if used + item.len() > 120 && !take.is_empty() {
                    take.push(format!("+{}", inputs.len() - take.len()));
                    break;
                }
                used += item.len() + 2;
                take.push(item.clone());
            }
            take.join("; ")
        };
        lines.push(format!("in: {shown}"));
    }
    let (parts, gives) = made(part);
    if !parts.is_empty() {
        let items: Vec<String> = parts
            .iter()
            .map(|(kind, names)| format!("{}: {kind}", names.join(", ")))
            .collect();
        lines.push(format!("has: {}", items.join("; ")));
    }
    if !gives.is_empty() {
        let head: Vec<&str> = gives.iter().map(String::as_str).take(10).collect();
        let more = gives.len().saturating_sub(head.len());
        let suffix = if more > 0 {
            format!(", +{more}")
        } else {
            String::new()
        };
        lines.push(format!("gives: {}{suffix}", head.join(", ")));
    }
    lines.push("example:".to_owned());
    lines.push(format!("  use {}", shelf.place));
    lines.push("  part demo {".to_owned());
    lines.push(format!(
        "    x = {} {{ {} }}",
        part.name.text,
        example_args(part)
    ));
    lines.push("  }".to_owned());
    lines.push(format!(
        "more: arc read {} {} --source",
        shelf.place, part.name.text
    ));
    if lines.len() > MAX_LINES {
        lines.truncate(MAX_LINES);
    }
    let mut out = String::new();
    for line in lines {
        out.line(format_args!("{line}"));
    }
    out
}

fn filter_card(file: &str, names: &[String], text: &str, like: &[String]) -> Outcome {
    let terms = crate::show::read::match_terms(like);
    if terms.is_empty() {
        return Ok((text.to_owned(), true));
    }
    let mut out = String::new();
    for line in text.lines() {
        let lower = line.to_lowercase();
        if terms.iter().any(|term| lower.contains(term.as_str())) {
            out.line(format_args!("{line}"));
        }
    }
    if !out.is_empty() {
        return Ok((out, true));
    }
    if library(file) {
        let ask = super::SourceAsk {
            mode: super::SourceMode::Full,
            lines: None,
            like,
        };
        return super::source(file, names, &ask);
    }
    Err(format!(
        "no card line matched `{}`\n    fix: try a shorter word or drop --match\n",
        like.join("`, `")
    ))
}

pub(crate) fn show(file: &str, names: &[String], like: &[String]) -> Outcome {
    if file == "std" && names.is_empty() {
        return filter_card(file, names, &overview(), like);
    }
    if file.starts_with("std/") && !library(file) {
        return Err(super::missing_library(file));
    }
    if !library(file) && file != "std" && names.is_empty() {
        return Err(format!(
            "--card shows library parts, not `{file}`\n    fix: `arc read {file} --kit` cards the parts it calls, or `arc read std --card PART`\n"
        ));
    }
    if library(file) && names.is_empty() {
        let shelf = opened(file)?;
        let mut out = String::new();
        for part in &shelf.file.parts {
            let told = short_about(part);
            let gap = if told.is_empty() { "" } else { " — " };
            out.line(format_args!("{}{gap}{told}", part.name.text));
        }
        return filter_card(file, names, &out, like);
    }
    let (mut out, mut lost) = (String::new(), String::new());
    let all_shelves: Vec<Shelf> = shelves().collect();
    for name in names {
        let head = name.split('.').next().unwrap_or(name);
        let found = if library(file) {
            let own = file.strip_suffix(".arcl").unwrap_or(file);
            all_shelves
                .iter()
                .find(|shelf| shelf.place == own && shelf.part(head).is_some())
                .or_else(|| all_shelves.iter().find(|shelf| shelf.part(head).is_some()))
        } else {
            all_shelves.iter().find(|shelf| shelf.part(head).is_some())
        };
        if let Some(shelf) = found
            && let Some(part) = shelf.part(head)
        {
            out.push_str(&one_card(shelf, part));
            continue;
        }
        let every: Vec<&str> = all_shelves
            .iter()
            .flat_map(|shelf| shelf.file.parts.iter().map(|part| part.name.text.as_str()))
            .collect();
        let fix = match nearest_within(head, every, 2) {
            Some(near) => {
                let place = all_shelves
                    .iter()
                    .find(|shelf| shelf.part(near).is_some())
                    .map_or("std", |shelf| shelf.place.as_str());
                format!("did you mean `{near}` of {place}?")
            }
            None => "`arc read std --card` lists every module".to_owned(),
        };
        lost.line(format_args!("no library part `{head}`\n    fix: {fix}"));
    }
    if out.is_empty() && !lost.is_empty() {
        return Err(lost);
    }
    if !like.is_empty() {
        if out.is_empty() {
            return Err(lost);
        }
        let (filtered, ok) = filter_card(file, names, &out, like)?;
        let mut combined = filtered;
        combined.push_str(&lost);
        return Ok((combined, ok && lost.is_empty()));
    }
    out.push_str(&lost);
    Ok((out, lost.is_empty()))
}

#[cfg(test)]
#[path = "summary.test.rs"]
mod tests;
