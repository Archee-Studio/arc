use arc_syntax::{Basis, Span, Token, TokenKind, lex};
use serde_json::{Value as Json, json};

use crate::hover::written;
use crate::jump::KEYS;
use crate::names::{Mark, Role, Symbol, What};
use crate::store::Store;
use crate::text::Lines;
use crate::view::View;

pub(crate) const COLOURS: [&str; 10] = [
    "keyword", "class", "struct", "function", "variable", "property", "number", "string",
    "comment", "operator",
];

fn colour(name: &str) -> u32 {
    let at = COLOURS.iter().position(|known| *known == name);
    at.and_then(|at| u32::try_from(at).ok()).unwrap_or(0)
}

fn basis(word: &str) -> bool {
    Basis::ALL.iter().any(|basis| basis.text() == word)
}

fn named(what: &What) -> &'static str {
    match what {
        What::Known(Symbol::Part { .. } | Symbol::Rule(_)) => "class",
        What::Known(Symbol::File(_)) => "string",
        What::Known(Symbol::Member { .. } | Symbol::Bind { .. }) => "variable",
        What::Solid(_) => "struct",
        What::Function(_) => "function",
        What::Slot(..) | What::Face | What::Word(_) | What::Data(_) => "property",
    }
}

fn advance_mark<'m>(marks: &'m [Mark], cursor: &mut usize, offset: usize) -> Option<&'m Mark> {
    while let Some(mark) = marks.get(*cursor) {
        if mark.span.start < offset {
            *cursor += 1;
        } else {
            break;
        }
    }
    let mut found = marks
        .get(*cursor)
        .filter(|mark| mark.span.start == offset)?;
    while let Some(next) = marks.get(*cursor + 1) {
        if next.span.start == offset {
            *cursor += 1;
            found = next;
        } else {
            break;
        }
    }
    Some(found)
}

fn contains_ci(haystack: &str, needle_lower: &str) -> bool {
    if needle_lower.is_empty() {
        return true;
    }
    if haystack.is_ascii() && needle_lower.is_ascii() {
        let hbytes = haystack.as_bytes();
        let nbytes = needle_lower.as_bytes();
        let Some((&first, rest)) = nbytes.split_first() else {
            return true;
        };
        if nbytes.len() > hbytes.len() {
            return false;
        }
        let limit = hbytes.len() - nbytes.len() + 1;
        let Some(heads) = hbytes.get(..limit) else {
            return false;
        };
        for (at, &byte) in heads.iter().enumerate() {
            if byte.to_ascii_lowercase() == first
                && let Some(tail) = hbytes.get(at + 1..at + 1 + rest.len())
                && tail.eq_ignore_ascii_case(rest)
            {
                return true;
            }
        }
        return false;
    }
    haystack.to_lowercase().contains(needle_lower)
}

fn block_ends(tokens: &[Token], starts: &[usize], text_len: usize) -> Vec<usize> {
    let mut order: Vec<(usize, usize)> = starts
        .iter()
        .copied()
        .enumerate()
        .map(|(idx, start)| (start, idx))
        .collect();
    order.sort_by_key(|(start, _)| *start);
    let mut ends = vec![text_len; starts.len()];
    let mut next_idx = 0_usize;
    let mut active: Option<usize> = None;
    let mut depth = 0_usize;
    let mut next_item = order.get(next_idx).copied();
    for token in tokens {
        match active {
            None => {
                if let Some((from, slot)) = next_item {
                    if token.span.start > from && matches!(token.kind, TokenKind::Mark("{")) {
                        active = Some(slot);
                        depth = 1;
                    }
                } else {
                    break;
                }
            }
            Some(slot) => match token.kind {
                TokenKind::Mark("{") => depth += 1,
                TokenKind::Mark("}") => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        if let Some(target) = ends.get_mut(slot) {
                            *target = token.span.end;
                        }
                        active = None;
                        next_idx += 1;
                        next_item = order.get(next_idx).copied();
                    }
                }
                _ => {}
            },
        }
    }
    ends
}

pub(crate) fn paint(view: &View) -> Vec<u32> {
    let source = &view.parsed.source;
    let lines = Lines::new(&source.text);
    let mut line_cur = lines.cursor();
    let (tokens, _) = lex(source);
    let marks = view.marks.as_slice();
    let mut mark_cur = 0_usize;
    let mut out = Vec::with_capacity(tokens.len() * 5);
    let mut last = lsp_types::Position::default();
    let mut until = 0;
    for (at, token) in tokens.iter().enumerate() {
        if token.span.start < until {
            continue;
        }
        let set = matches!(
            tokens.get(at + 1).map(|next| &next.kind),
            Some(TokenKind::Mark("="))
        );
        let told = matches!(
            tokens.get(at + 1).map(|next| &next.kind),
            Some(TokenKind::Text(_))
        );
        let mark = advance_mark(marks, &mut mark_cur, token.span.start);
        let name = match (&token.kind, mark) {
            (TokenKind::Word(_) | TokenKind::Mark("."), Some(found)) => named(&found.what),
            (TokenKind::Word(word), None) if KEYS.contains(&word.as_str()) && !set => "keyword",
            (TokenKind::Word(word), None) if told && basis(word) => "keyword",
            (TokenKind::Word(_), None) => "property",
            (TokenKind::Number { .. }, _) => "number",
            (TokenKind::Text(_), _) => "string",
            (TokenKind::Comment, _) => "comment",
            (
                TokenKind::Mark(
                    "=" | "+" | "-" | "*" | "/" | "^" | "<" | ">" | "<=" | ">=" | "==" | "!=",
                ),
                _,
            ) => "operator",
            _ => continue,
        };
        let end = match mark {
            Some(found) if matches!(found.what, What::Known(Symbol::File(_))) => found.span.end,
            _ => token.span.end,
        };
        until = end;
        let start = line_cur.position(token.span.start);
        let stop = line_cur.position(end);
        let down = start.line - last.line;
        let across = if down == 0 {
            start.character - last.character
        } else {
            start.character
        };
        let made = mark.is_some_and(|found| found.role == Role::Made);
        let width = stop.character.saturating_sub(start.character);
        out.extend([down, across, width, colour(name), u32::from(made)]);
        last = start;
    }
    out
}

fn item(
    lines: &Lines<'_>,
    name: &arc_syntax::Name,
    whole: Span,
    kind: u32,
    detail: &str,
    children: Vec<Json>,
) -> Json {
    json!({
        "name": name.text,
        "detail": detail,
        "kind": kind,
        "range": lines.range(whole),
        "selectionRange": lines.range(name.span),
        "children": children,
    })
}

pub(crate) fn outline(store: &Store, view: &View) -> Vec<Json> {
    let source = &view.parsed.source;
    let file = &view.parsed.file;
    let lines = Lines::new(&source.text);
    let (tokens, _) = lex(source);
    let starts: Vec<usize> = file
        .parts
        .iter()
        .map(|part| part.name.span.start)
        .chain(file.rules.iter().map(|rule| rule.name.span.start))
        .collect();
    let ends = block_ends(&tokens, &starts, source.text.len());
    let mut out = Vec::with_capacity(starts.len());
    for (idx, part) in file.parts.iter().enumerate() {
        let end = ends.get(idx).copied().unwrap_or(source.text.len());
        let own = Span {
            start: part.name.span.start,
            end,
        };
        let members = part.members.iter().filter_map(arc_syntax::Member::name);
        let children = members.map(|name| {
            let detail = written(store, &source.name, &part.name.text, &name.text);
            let detail = detail.unwrap_or_default();
            let detail = detail
                .split_once(['=', ':'])
                .map_or("", |(_, text)| text.trim());
            item(&lines, name, name.span, 8, detail, Vec::new())
        });
        out.push(item(&lines, &part.name, own, 5, "part", children.collect()));
    }
    let rule_base = file.parts.len();
    for (offset, rule) in file.rules.iter().enumerate() {
        let end = ends
            .get(rule_base + offset)
            .copied()
            .unwrap_or(source.text.len());
        let own = Span {
            start: rule.name.span.start,
            end,
        };
        out.push(item(&lines, &rule.name, own, 12, "rule", Vec::new()));
    }
    out
}

pub(crate) fn parts(store: &Store, wanted: &str) -> Vec<Json> {
    let wanted = wanted.to_lowercase();
    let mut names = store.everything();
    names.extend(
        store
            .stock()
            .iter()
            .map(|parsed| parsed.source.name.clone()),
    );
    let mut out = Vec::new();
    for file in names {
        let Some(parsed) = store.parsed(&file) else {
            continue;
        };
        let lines = Lines::new(&parsed.source.text);
        let parts = parsed.file.parts.iter().map(|part| (&part.name, 5));
        let rules = parsed.file.rules.iter().map(|rule| (&rule.name, 12));
        for (name, kind) in parts.chain(rules) {
            if !contains_ci(&name.text, &wanted) {
                continue;
            }
            if let Some(uri) = store.uri(&file) {
                out.push(json!({
                    "name": name.text,
                    "kind": kind,
                    "containerName": file,
                    "location": { "uri": uri, "range": lines.range(name.span) },
                }));
            }
        }
    }
    out
}
