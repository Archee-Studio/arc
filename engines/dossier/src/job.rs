use std::path::Path;

use arc_design::{Node, Value};

use super::piece::{Cell, Piece, Role, Run, Table};
use super::speech::{Speech, capital};

type Home<'h> = (&'h Node, Speech);

#[derive(Default)]
pub(super) struct Job {
    pub(super) title: Option<String>,
    pub(super) before: Vec<Piece>,
    pub(super) after: Vec<Piece>,
}

fn value((root, speech): Home<'_>, path: &str) -> Option<String> {
    let path = path
        .strip_prefix(&format!("{}.", root.name))
        .unwrap_or(path);
    let (inner, name) = path.rsplit_once('.').unwrap_or(("", path));
    let mut node = root;
    for name in inner.split('.').filter(|name| !name.is_empty()) {
        node = node.nodes.iter().find(|node| node.name == name)?;
    }
    match node.fact(name)? {
        value @ Value::Number(_) => Some(speech.shown(value)),
        _ => None,
    }
}

pub(super) fn source_text(speech: Speech, text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    let doc = speech.say("Source document");
    let page_word = if speech.foreign { "tr." } else { "p." };
    while let Some(at) = rest.find("file: ") {
        let (before, after) = rest.split_at(at);
        out.push_str(before);
        let tail = after.get(6..).unwrap_or("");
        let end = tail
            .find(';')
            .or_else(|| tail.find('\n'))
            .unwrap_or(tail.len());
        let cite = tail.get(..end).unwrap_or(tail).trim();
        let formatted = if let Some((_, page)) = cite.rsplit_once(", page ") {
            let num = page.trim();
            format!("{doc}, {page_word} {num}")
        } else {
            doc.clone()
        };
        out.push_str(&formatted);
        rest = tail.get(end..).unwrap_or("");
    }
    out.push_str(rest);
    for (raw, vi, en) in tokens() {
        let to = if speech.foreign { vi } else { en };
        out = speech.swap(&out, raw, to);
    }
    out
}

const TOKENS: &str = include_str!("job.txt");

fn tokens() -> impl Iterator<Item = (&'static str, &'static str, &'static str)> {
    TOKENS.lines().filter_map(|line| {
        let mut parts = line.split('|').map(str::trim);
        Some((parts.next()?, parts.next()?, parts.next()?))
    })
}

fn inline(home: Home<'_>, text: &str) -> Vec<Run> {
    let scrubbed = source_text(home.1, text);
    let mut out = Vec::new();
    for (turn, piece) in scrubbed.split('`').enumerate() {
        if piece.is_empty() {
            continue;
        }
        if turn % 2 == 0 {
            for (turn, piece) in piece.split("**").enumerate() {
                if piece.is_empty() {
                    continue;
                }
                out.push(if turn % 2 == 0 {
                    Run::Text(piece.to_owned())
                } else {
                    Run::Strong(piece.to_owned())
                });
            }
        } else if let Some(value) = value(home, piece) {
            out.push(Run::Value(piece.to_owned(), value));
        } else {
            out.push(Run::Code(piece.to_owned()));
        }
    }
    out
}

fn header_cell(home: Home<'_>, cell: &str) -> Cell {
    let trimmed = cell.trim();
    if home.1.foreign
        && let Some(known) = home.1.known(trimmed)
    {
        return Run::text(capital(known));
    }
    inline(home, trimmed)
}

fn lead(speech: Speech, line: &str) -> String {
    if !speech.foreign {
        return line.to_owned();
    }
    for prefix in ["Out of scope", "Duty"] {
        if let Some(rest) = line.strip_prefix(&format!("{prefix}:")) {
            return format!("{}:{rest}", capital(&speech.say(prefix)));
        }
    }
    line.to_owned()
}

fn table(home: Home<'_>, rows: &[&str], out: &mut Vec<Piece>) {
    let cells = |row: &str, most: usize| -> Vec<Cell> {
        let row = row.trim().trim_matches('|');
        row.splitn(most, '|')
            .map(|cell| inline(home, cell.trim()))
            .collect()
    };
    let Some((head, rest)) = rows.split_first() else {
        return;
    };
    let heads: Vec<Cell> = head
        .trim()
        .trim_matches('|')
        .split('|')
        .map(|cell| header_cell(home, cell))
        .collect();
    let wide = heads.len();
    let rule = |row: &&&str| !row.chars().all(|c| matches!(c, '|' | '-' | ':' | ' '));
    let rows = rest.iter().filter(rule).map(|row| {
        let mut row = cells(row, wide);
        row.resize(wide, Vec::new());
        row
    });
    out.push(Piece::Table(Table {
        role: Role::Plain,
        number: String::new(),
        title: String::new(),
        wide: vec![1; wide],
        rows: rows.collect(),
        heads,
    }));
}

fn numbered(line: &str) -> bool {
    line.split_once(". ").is_some_and(|(count, _)| {
        !count.is_empty() && count.bytes().all(|byte| byte.is_ascii_digit())
    })
}

fn write(home: Home<'_>, body: &str, job: &mut Job) {
    let (mut rows, mut points): (Vec<&str>, Vec<Vec<Run>>) = (Vec::new(), Vec::new());
    let mut text: Vec<&str> = Vec::new();
    let mut after = false;
    for line in body.lines().chain([""]) {
        let line = line.trim_end();
        let out = if after {
            &mut job.after
        } else {
            &mut job.before
        };
        if line.starts_with('|') {
            rows.push(line);
            continue;
        }
        table(home, &rows, out);
        rows.clear();
        if let Some(point) = line.strip_prefix("- ") {
            let runs = inline(home, point);
            if !points.contains(&runs) {
                points.push(runs);
            }
            continue;
        }
        if !points.is_empty() {
            out.push(Piece::Points(std::mem::take(&mut points)));
        }
        let head = line.strip_prefix("## ").or_else(|| line.strip_prefix("# "));
        if numbered(line) && !text.is_empty() {
            out.push(Piece::Text(inline(home, &lead(home.1, &text.join(" ")))));
            text.clear();
        }
        if head.is_none() && !line.is_empty() {
            text.push(line);
            continue;
        }
        if !text.is_empty() {
            let joined = lead(home.1, &text.join(" "));
            out.push(Piece::Text(inline(home, &joined)));
            text.clear();
        }
        if let Some(title) = line.strip_prefix("# ") {
            job.title = Some(title.to_owned());
        } else if let Some(head) = line.strip_prefix("## ") {
            let is_open = head.starts_with("Open");
            after = after || is_open;
            let out = if after {
                &mut job.after
            } else {
                &mut job.before
            };
            let title = if head == "Open" && home.1.foreign {
                home.1.say("Open issues")
            } else if let Some(known) = home.1.known(head.trim()) {
                capital(known)
            } else {
                head.to_owned()
            };
            out.push(Piece::Part(title));
        }
    }
}

pub(super) fn job(file: &str, root: &Node, speech: Speech) -> Job {
    let file = Path::new(file);
    let mut job = Job::default();
    let beside = [file.with_file_name("job.md"), file.with_extension("md")];
    for path in beside {
        let Ok(text) = std::fs::read_to_string(path) else {
            continue;
        };
        let Some((head, body)) = text
            .strip_prefix("---\n")
            .and_then(|rest| rest.split_once("\n---\n"))
        else {
            continue;
        };
        if head.lines().any(|line| line.trim() == "type: job") {
            write((root, speech), body, &mut job);
            break;
        }
    }
    job
}

#[cfg(test)]
#[path = "job.test.rs"]
mod tests;
