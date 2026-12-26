use arc_syntax::{Source, Token, TokenKind, lex, parse};

fn is_iso_fit_class(word: &str) -> bool {
    let bytes = word.as_bytes();
    let split = bytes
        .iter()
        .position(|b| !b.is_ascii_alphabetic())
        .unwrap_or(bytes.len());
    if !(1..=2).contains(&split) || split == bytes.len() || bytes.len() - split > 2 {
        return false;
    }
    let Some(letters) = word.get(..split) else {
        return false;
    };
    let Some(digits) = bytes.get(split..) else {
        return false;
    };
    let all_upper = letters.bytes().all(|b| b.is_ascii_uppercase());
    let all_lower = letters.bytes().all(|b| b.is_ascii_lowercase());
    if !(all_upper || all_lower) {
        return false;
    }
    let known = matches!(
        letters.to_ascii_lowercase().as_str(),
        "a" | "b"
            | "c"
            | "cd"
            | "d"
            | "e"
            | "ef"
            | "f"
            | "fg"
            | "g"
            | "h"
            | "j"
            | "js"
            | "k"
            | "m"
            | "n"
            | "p"
            | "r"
            | "s"
            | "t"
            | "u"
            | "v"
            | "x"
            | "y"
            | "z"
            | "za"
            | "zb"
            | "zc"
    );
    if !known {
        return false;
    }
    let mut grade = 0_u16;
    for &byte in digits {
        if !byte.is_ascii_digit() {
            return false;
        }
        grade = grade * 10 + u16::from(byte - b'0');
    }
    grade <= 18
}

fn is_iso_fit_spec(spec: &str) -> bool {
    if let Some((first, second)) = spec.split_once('/') {
        !second.contains('/') && is_iso_fit_class(first) && is_iso_fit_class(second)
    } else {
        is_iso_fit_class(spec)
    }
}

fn apply_edits_checked(text: &str, mut edits: Vec<(usize, usize, String)>) -> (String, bool) {
    if edits.is_empty() {
        return (text.to_owned(), false);
    }
    edits.sort_by_key(|(start, end, _)| (*start, *end));
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0_usize;
    let mut skipped_overlap = false;
    for (start, end, replacement) in edits {
        if start > end || end > text.len() {
            continue;
        }
        if start < cursor {
            skipped_overlap = true;
            continue;
        }
        if let Some(chunk) = text.get(cursor..start) {
            out.push_str(chunk);
        }
        out.push_str(&replacement);
        cursor = end;
    }
    if let Some(tail) = text.get(cursor..) {
        out.push_str(tail);
    }
    (out, skipped_overlap)
}

fn non_trivia(tokens: &[Token]) -> Vec<&Token> {
    tokens
        .iter()
        .filter(|t| {
            !matches!(
                t.kind,
                TokenKind::Newline | TokenKind::Comment | TokenKind::End
            )
        })
        .collect()
}

fn upright_edits(_text: &str, tokens: &[Token]) -> Vec<(usize, usize, String)> {
    let sig = non_trivia(tokens);
    let wanted = ["front left", "front right", "back left", "back right"];
    let mut edits = Vec::new();
    let mut idx = 0_usize;
    while idx < sig.len() {
        let Some(open) = sig.get(idx) else {
            break;
        };
        if !matches!(open.kind, TokenKind::Mark("[")) {
            idx += 1;
            continue;
        }
        let mut texts = Vec::new();
        let mut pos = idx + 1;
        let mut ok = true;
        for _ in 0..4 {
            match sig.get(pos).map(|t| &t.kind) {
                Some(TokenKind::Text(s)) => {
                    texts.push(s.as_str());
                    pos += 1;
                }
                _ => {
                    ok = false;
                    break;
                }
            }
            if texts.len() < 4 {
                if matches!(sig.get(pos).map(|t| &t.kind), Some(TokenKind::Mark(","))) {
                    pos += 1;
                } else {
                    ok = false;
                    break;
                }
            } else if matches!(sig.get(pos).map(|t| &t.kind), Some(TokenKind::Mark(","))) {
                pos += 1;
            }
        }
        if ok
            && texts.as_slice() == wanted
            && let Some(close) = sig.get(pos)
            && matches!(close.kind, TokenKind::Mark("]"))
        {
            edits.push((open.span.start, close.span.end, "[\"upright\"]".to_owned()));
            idx = pos + 1;
            continue;
        }
        idx += 1;
    }
    edits
}

fn needs_parens_before_at(arg: &[&Token]) -> bool {
    let mut depth = 0_usize;
    for (idx, tok) in arg.iter().enumerate() {
        match &tok.kind {
            TokenKind::Mark("{" | "[" | "(") => depth += 1,
            TokenKind::Mark("}" | "]" | ")") => depth = depth.saturating_sub(1),
            _ if depth == 0 => {
                let is_bin = match &tok.kind {
                    TokenKind::Mark(
                        "+" | "-" | "*" | "/" | "^" | "==" | "!=" | "<" | "<=" | ">" | ">=" | "|>"
                        | "??" | ".." | "..=" | "~=",
                    ) => idx > 0,
                    TokenKind::Word(w) => matches!(w.as_str(), "and" | "or" | "as" | "in"),
                    _ => false,
                };
                if is_bin {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

fn fit_call_edits(text: &str, tokens: &[Token]) -> Vec<(usize, usize, String)> {
    let sig = non_trivia(tokens);
    let mut edits = Vec::new();
    let mut idx = 0_usize;
    while idx + 4 < sig.len() {
        let (Some(name_tok), Some(open_tok)) = (sig.get(idx), sig.get(idx + 1)) else {
            break;
        };
        if !matches!(&name_tok.kind, TokenKind::Word(w) if w == "fit")
            || !matches!(open_tok.kind, TokenKind::Mark("("))
            || name_tok.span.end != open_tok.span.start
        {
            idx += 1;
            continue;
        }
        let mut depth = 1_usize;
        let mut comma_idx = None;
        let mut close_idx = None;
        let mut extra_comma = false;
        let mut pos = idx + 2;
        while let Some(tok) = sig.get(pos) {
            match tok.kind {
                TokenKind::Mark("{" | "[" | "(") => depth += 1,
                TokenKind::Mark("}" | "]") => depth = depth.saturating_sub(1),
                TokenKind::Mark(")") => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        close_idx = Some(pos);
                        break;
                    }
                }
                TokenKind::Mark(",") if depth == 1 => {
                    if comma_idx.is_none() {
                        comma_idx = Some(pos);
                    } else {
                        extra_comma = true;
                    }
                }
                _ => {}
            }
            pos += 1;
        }
        if let (Some(comma), Some(close)) = (comma_idx, close_idx)
            && let Some(arg_slice) = sig.get(idx + 2..comma)
            && !arg_slice.is_empty()
            && let Some(spec_tok) = sig.get(comma + 1)
            && let TokenKind::Text(spec) = &spec_tok.kind
            && is_iso_fit_spec(spec)
        {
            let tail_ok = if extra_comma {
                comma + 3 == close
                    && matches!(
                        sig.get(comma + 2).map(|t| &t.kind),
                        Some(TokenKind::Mark(","))
                    )
            } else {
                comma + 2 == close
            };
            if tail_ok
                && let (Some(arg_first), Some(arg_last), Some(close_tok)) =
                    (arg_slice.first(), arg_slice.last(), sig.get(close))
                && let Some(raw_arg) = text.get(arg_first.span.start..arg_last.span.end)
            {
                let lhs = if needs_parens_before_at(arg_slice) {
                    format!("({raw_arg})")
                } else {
                    raw_arg.to_owned()
                };
                edits.push((
                    name_tok.span.start,
                    close_tok.span.end,
                    format!("{lhs} @ {spec}"),
                ));
                idx = close + 1;
                continue;
            }
        }
        idx += 1;
    }
    edits
}

fn zero_mm_edits(text: &str, tokens: &[Token]) -> Vec<(usize, usize, String)> {
    let mut edits = Vec::new();
    let mut prev_sig: Option<&Token> = None;
    for (idx, tok) in tokens.iter().enumerate() {
        if matches!(
            tok.kind,
            TokenKind::Newline | TokenKind::Comment | TokenKind::End
        ) {
            continue;
        }
        let next_sig = tokens.iter().skip(idx + 1).find(|t| {
            !matches!(
                t.kind,
                TokenKind::Newline | TokenKind::Comment | TokenKind::End
            )
        });
        if let TokenKind::Number {
            value,
            unit: Some(unit),
            fit: None,
        } = &tok.kind
            && *value == 0.0
            && unit.name == "mm"
        {
            let raw = text.get(tok.span.start..tok.span.end).unwrap_or("");
            let num_part = raw
                .trim_end()
                .strip_suffix("mm")
                .map(str::trim)
                .unwrap_or("");
            let is_plain_zero = !num_part.is_empty()
                && num_part.bytes().all(|b| b == b'0' || b == b'.')
                && num_part.bytes().filter(|b| *b == b'.').count() <= 1;
            let bad_prev = prev_sig.is_some_and(|p| {
                matches!(
                    p.kind,
                    TokenKind::Mark(".." | "..=" | "+-" | "@" | "\u{00d8}" | "-")
                )
            });
            let bad_next = next_sig.is_some_and(|n| match &n.kind {
                TokenKind::Mark(".." | "..=" | "+-" | "@") => true,
                TokenKind::Word(w) => w == "as",
                _ => false,
            });
            if is_plain_zero && !bad_prev && !bad_next {
                edits.push((tok.span.start, tok.span.end, "0".to_owned()));
            }
        }
        prev_sig = Some(tok);
    }
    edits
}

const NON_CUT_NAMES: &[&str] = &[
    "cut", "in", "let", "check", "join", "part", "rule", "change", "need", "test", "when", "with",
    "default", "export", "use", "type", "stack",
];

fn match_brace_close(tokens: &[Token], open_idx: usize) -> Option<usize> {
    let mut depth = 0_usize;
    for (idx, tok) in tokens.iter().enumerate().skip(open_idx) {
        match tok.kind {
            TokenKind::Mark("{") => depth += 1,
            TokenKind::Mark("}") => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(idx);
                }
            }
            _ => {}
        }
    }
    None
}

fn find_cut_true_edit(
    tokens: &[Token],
    open_idx: usize,
    close_idx: usize,
) -> Option<(usize, usize, String)> {
    let mut depth = 0_usize;
    let mut idx = open_idx + 1;
    while idx + 2 < close_idx {
        let Some(tok) = tokens.get(idx) else {
            break;
        };
        match tok.kind {
            TokenKind::Mark("{" | "[" | "(") => depth += 1,
            TokenKind::Mark("}" | "]" | ")") => depth = depth.saturating_sub(1),
            TokenKind::Word(ref w) if depth == 0 && w == "cut" => {
                let Some(eq_tok) = tokens.get(idx + 1) else {
                    idx += 1;
                    continue;
                };
                let Some(val_tok) = tokens.get(idx + 2) else {
                    idx += 1;
                    continue;
                };
                if !matches!(eq_tok.kind, TokenKind::Mark("="))
                    || !matches!(&val_tok.kind, TokenKind::Word(v) if v == "true")
                {
                    idx += 1;
                    continue;
                }
                let after = tokens.get(idx + 3);
                let prev = if idx > open_idx + 1 {
                    tokens.get(idx - 1)
                } else {
                    None
                };
                let (del_start, del_end) = match (prev, after) {
                    (_, Some(next)) if matches!(next.kind, TokenKind::Mark(",")) => {
                        let start = if let Some(p) = prev
                            && matches!(p.kind, TokenKind::Newline)
                        {
                            p.span.start
                        } else {
                            tok.span.start
                        };
                        (start, next.span.end)
                    }
                    (Some(p), _) if matches!(p.kind, TokenKind::Mark(",")) => {
                        (p.span.start, val_tok.span.end)
                    }
                    (Some(p), Some(next))
                        if matches!(p.kind, TokenKind::Newline)
                            && matches!(next.kind, TokenKind::Newline) =>
                    {
                        (p.span.start, val_tok.span.end)
                    }
                    _ => (tok.span.start, val_tok.span.end),
                };
                let next_ok = after.is_some_and(|n| {
                    matches!(
                        n.kind,
                        TokenKind::Mark("," | "}" | ";") | TokenKind::Newline
                    )
                });
                if !next_ok {
                    return None;
                }
                return Some((del_start, del_end, String::new()));
            }
            _ => {}
        }
        idx += 1;
    }
    None
}

fn cut_prefix_edits(_text: &str, tokens: &[Token]) -> Vec<(usize, usize, String)> {
    let mut edits = Vec::new();
    let mut stmt_depth = 0_usize;
    let mut in_stmt_block: Vec<bool> = Vec::new();
    let mut idx = 0_usize;
    while idx < tokens.len() {
        let Some(tok) = tokens.get(idx) else {
            break;
        };
        if matches!(tok.kind, TokenKind::Word(ref w) if w == "part" || w == "when") {
            let mut scan = idx + 1;
            while let Some(t) = tokens.get(scan) {
                if matches!(t.kind, TokenKind::Mark("{")) {
                    in_stmt_block.push(true);
                    stmt_depth += 1;
                    idx = scan + 1;
                    break;
                }
                if matches!(t.kind, TokenKind::Newline | TokenKind::End) {
                    idx = scan + 1;
                    break;
                }
                scan += 1;
            }
            continue;
        }
        if matches!(tok.kind, TokenKind::Mark("}")) {
            if let Some(is_stmt) = in_stmt_block.pop()
                && is_stmt
            {
                stmt_depth = stmt_depth.saturating_sub(1);
            }
            idx += 1;
            continue;
        }
        if matches!(tok.kind, TokenKind::Mark("{")) {
            in_stmt_block.push(false);
            idx += 1;
            continue;
        }
        let at_stmt_level = in_stmt_block.last().copied().unwrap_or(false) && stmt_depth > 0;
        let line_start = idx == 0
            || matches!(
                tokens.get(idx - 1).map(|t| &t.kind),
                Some(TokenKind::Newline | TokenKind::Mark(";"))
            );
        if at_stmt_level
            && line_start
            && let TokenKind::Word(name) = &tok.kind
            && !NON_CUT_NAMES.contains(&name.as_str())
            && matches!(
                tokens.get(idx + 1).map(|t| &t.kind),
                Some(TokenKind::Mark("="))
            )
            && matches!(
                tokens.get(idx + 2).map(|t| &t.kind),
                Some(TokenKind::Word(_))
            )
            && matches!(
                tokens.get(idx + 3).map(|t| &t.kind),
                Some(TokenKind::Mark("{"))
            )
            && let Some(close_idx) = match_brace_close(tokens, idx + 3)
            && let Some(cut_edit) = find_cut_true_edit(tokens, idx + 3, close_idx)
        {
            edits.push((tok.span.start, tok.span.start, "cut ".to_owned()));
            edits.push(cut_edit);
            idx = close_idx + 1;
            continue;
        }
        idx += 1;
    }
    edits
}

type EditStep = fn(&str, &[Token]) -> Vec<(usize, usize, String)>;

const EDIT_STEPS: [EditStep; 4] = [
    upright_edits,
    fit_call_edits,
    cut_prefix_edits,
    zero_mm_edits,
];

pub(super) fn canonicalize(name: &str, text: &str) -> (String, bool) {
    let mut current = text.to_owned();
    let mut changed = false;
    for _pass in 0..4 {
        let src = Source::new(name, &current);
        let (tokens, _) = lex(&src);
        let mut combined = Vec::new();
        for step in EDIT_STEPS {
            combined.extend(step(&current, &tokens));
        }
        if combined.is_empty() {
            break;
        }
        let (next, had_overlap) = apply_edits_checked(&current, combined);
        if next != current && parse(&Source::new(name, &next)).1.is_empty() {
            current = next;
            changed = true;
            if !had_overlap {
                break;
            }
            continue;
        }
        let prev = current.clone();
        let mut progressed = false;
        for step in EDIT_STEPS {
            let step_src = Source::new(name, &current);
            let (step_tokens, _) = lex(&step_src);
            let edits = step(&current, &step_tokens);
            if edits.is_empty() {
                continue;
            }
            let (step_next, _) = apply_edits_checked(&current, edits);
            if step_next != current && parse(&Source::new(name, &step_next)).1.is_empty() {
                current = step_next;
                changed = true;
                progressed = true;
            }
        }
        if !progressed || current == prev {
            break;
        }
    }
    (current, changed)
}
