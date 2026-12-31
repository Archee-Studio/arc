use std::collections::{BTreeMap, BTreeSet};

use arc_compiler::syntax::lexer::lex;
use arc_compiler::syntax::{Token, TokenKind as K};

const MAX_PASSES: usize = 8;
const PASS_ORDER: [&str; 5] = [
    "keyword-alias",
    "enum-shorthand",
    "param-alias",
    "dedup-use",
    "auto-import",
];
const AUTO_IMPORTS: [(&str, &str); 15] = [
    ("cylinder", "std.mcad.shape"),
    ("block", "std.mcad.shape"),
    ("tube", "std.mcad.shape"),
    ("revolve", "std.mcad.shape"),
    ("extrude", "std.mcad.shape"),
    ("hex", "std.mcad.shape"),
    ("bolt", "std.mcad.fasteners.bolt"),
    ("nut", "std.mcad.fasteners.nut"),
    ("spring_washer", "std.mcad.fasteners.washer"),
    ("taper_pin", "std.mcad.fasteners.pin"),
    ("Cad", "std.paper.sheet"),
    ("Dim", "std.paper.sheet"),
    ("Title", "std.paper.sheet"),
    ("Style", "std.paper.sheet"),
    ("Open", "std.paper.sheet"),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TextEdit {
    pub start: usize,
    pub end: usize,
    pub replacement: String,
    pub pass: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AutoFixResult {
    pub rewritten: String,
    pub passes: Vec<(&'static str, usize)>,
}

#[derive(Debug, Clone, Copy)]
struct SigTok {
    kind: K,
    start: usize,
    end: usize,
    nl_before: bool,
    in_use: bool,
}

#[derive(Debug)]
enum Delim {
    Call { callee: String, existing: BTreeSet<String> },
    Other,
}

pub(crate) fn has_line_comment(source: &str) -> bool {
    lex(source).iter().any(|t| t.kind == K::LineComment)
}

pub(crate) fn safe_fixes(source: &str) -> AutoFixResult {
    let mut cur = source.to_owned();
    let mut totals: BTreeMap<&'static str, usize> = BTreeMap::new();
    for _ in 0..MAX_PASSES {
        let tokens = lex(&cur);
        let sig = significant_tokens(&tokens);
        let mut edits = Vec::new();
        collect_keyword_aliases(&cur, &sig, &mut edits);
        collect_enum_shorthands(&cur, &sig, &mut edits);
        collect_param_aliases(&cur, &sig, &mut edits);
        collect_dedup_uses(&cur, &tokens, &mut edits);
        collect_auto_imports(&cur, &tokens, &sig, &mut edits);
        if edits.is_empty() {
            break;
        }
        let (next, applied) = apply_edits(&cur, edits);
        if next == cur || applied.is_empty() {
            break;
        }
        for (pass, n) in applied {
            let slot = totals.entry(pass).or_insert(0);
            *slot = slot.saturating_add(n);
        }
        cur = next;
    }
    let passes = PASS_ORDER
        .into_iter()
        .filter_map(|p| totals.get(p).copied().filter(|&n| n > 0).map(|n| (p, n)))
        .collect();
    AutoFixResult { rewritten: cur, passes }
}

fn s_pos(t: &Token) -> usize {
    usize::try_from(t.span.start).unwrap_or(usize::MAX)
}

fn e_pos(t: &Token) -> usize {
    usize::try_from(t.span.end).unwrap_or(usize::MAX)
}

fn text(src: &str, s: usize, e: usize) -> &str {
    src.get(s..e).unwrap_or("")
}

fn upper(s: &str) -> bool {
    s.chars().next().is_some_and(|c| c.is_ascii_uppercase())
}

fn is_decl(k: K) -> bool {
    matches!(k, K::Part | K::Fn | K::Type | K::Enum | K::Trait | K::Port | K::Layer)
}

fn significant_tokens(tokens: &[Token]) -> Vec<SigTok> {
    let mut out = Vec::with_capacity(tokens.len());
    let (mut saw_nl, mut in_use, mut braces) = (true, false, 0_usize);
    for t in tokens {
        match t.kind {
            K::Eof => break,
            K::Newline => {
                saw_nl = true;
                if in_use && braces == 0 {
                    in_use = false;
                }
            }
            K::Whitespace | K::LineComment | K::DocComment | K::InnerDocComment => {}
            k => {
                if k == K::Use && saw_nl {
                    in_use = true;
                    braces = 0;
                } else if in_use {
                    match k {
                        K::LBrace => braces = braces.saturating_add(1),
                        K::RBrace => braces = braces.saturating_sub(1),
                        K::Semi if braces == 0 => in_use = false,
                        _ => {}
                    }
                }
                out.push(SigTok { kind: k, start: s_pos(t), end: e_pos(t), nl_before: saw_nl, in_use });
                saw_nl = false;
            }
        }
    }
    out
}

fn is_cont(k: K) -> bool {
    matches!(k, K::Plus | K::Minus | K::Star | K::Slash | K::Caret | K::Percent | K::AndAnd | K::OrOr | K::Bang | K::EqEq | K::BangEq | K::LtEq | K::GtEq | K::Lt | K::Gt | K::DotDot | K::DotDotEq | K::Arrow | K::FatArrow | K::PipeArrow | K::Pipe | K::At | K::Assign | K::Comma | K::Colon | K::Dot | K::Hash)
}

fn is_bad_next(k: K) -> bool {
    matches!(k, K::Assign | K::Colon | K::Comma | K::Dot | K::RParen | K::RBracket | K::RBrace | K::Semi | K::Eof)
}

fn is_stmt_start(sig: &[SigTok], i: usize, pd: usize, bd: usize) -> bool {
    if pd > 0 || bd > 0 {
        return false;
    }
    let Some(cur) = sig.get(i) else { return false };
    let Some(prev) = i.checked_sub(1).and_then(|p| sig.get(p)) else { return true };
    matches!(prev.kind, K::LBrace | K::Semi) || (cur.nl_before && !is_cont(prev.kind))
}

fn same_line(src: &str, s: usize, e: usize) -> bool {
    src.get(s..e).is_some_and(|g| !g.contains('\n') && !g.contains('\r'))
}

fn collect_keyword_aliases(src: &str, sig: &[SigTok], edits: &mut Vec<TextEdit>) {
    let (mut pd, mut bd) = (0_usize, 0_usize);
    let (mut blocks, mut pending): (Vec<bool>, Option<bool>) = (Vec::new(), None);
    for (i, cur) in sig.iter().enumerate() {
        match cur.kind {
            K::Fn => pending = Some(true),
            k if is_decl(k) || k == K::Test => pending = Some(false),
            K::LParen => pd = pd.saturating_add(1),
            K::RParen => pd = pd.saturating_sub(1),
            K::LBracket => bd = bd.saturating_add(1),
            K::RBracket => bd = bd.saturating_sub(1),
            K::LBrace => blocks.push(pending.take().unwrap_or_else(|| blocks.last().copied().unwrap_or(false))),
            K::RBrace => { let _ = blocks.pop(); }
            K::Semi if pd == 0 => pending = None,
            _ => {}
        }
        if cur.in_use || cur.kind != K::Ident || blocks.is_empty() || !is_stmt_start(sig, i, pd, bd) {
            continue;
        }
        let Some(next) = sig.get(i.saturating_add(1)).filter(|n| !is_bad_next(n.kind)) else { continue };
        let word = text(src, cur.start, cur.end);
        if matches!(word, "assert" | "invariant") {
            edits.push(TextEdit { start: cur.start, end: cur.end, replacement: "require".to_owned(), pass: "keyword-alias" });
        } else if word == "return" && blocks.last().copied().unwrap_or(false) && same_line(src, cur.end, next.start) {
            edits.push(TextEdit { start: cur.start, end: next.start, replacement: String::new(), pass: "keyword-alias" });
        }
    }
}

fn collect_enum_shorthands(src: &str, sig: &[SigTok], edits: &mut Vec<TextEdit>) {
    let mut i = 0_usize;
    while let (Some(a), Some(b), Some(c), Some(d)) = (sig.get(i), sig.get(i + 1), sig.get(i + 2), sig.get(i + 3)) {
        let prev_bad = i.checked_sub(1).and_then(|p| sig.get(p)).is_some_and(|p| matches!(p.kind, K::Dot | K::Colon));
        let next_path = sig.get(i + 4).zip(sig.get(i + 5)).is_some_and(|(x, y)| x.kind == K::Colon && y.kind == K::Colon && x.end == y.start);
        let adj = a.end == b.start && b.end == c.start && c.end == d.start;
        if !a.in_use && !prev_bad && !next_path && adj && a.kind == K::Ident && b.kind == K::Colon && c.kind == K::Colon && d.kind == K::Ident && upper(text(src, a.start, a.end)) && upper(text(src, d.start, d.end)) {
            edits.push(TextEdit { start: a.start, end: d.start, replacement: ".".to_owned(), pass: "enum-shorthand" });
            i = i.saturating_add(4);
            continue;
        }
        i = i.saturating_add(1);
    }
}

fn alias_for(callee: &str, param: &str) -> Option<&'static str> {
    match (callee, param) {
        ("cylinder" | "tube" | "cone", "diameter") => Some("d"),
        ("cylinder" | "tube" | "cone", "height" | "h") => Some("length"),
        ("block", "h") => Some("height"),
        ("fillet" | "Arc" | "Open", "rad") => Some("r"),
        _ => None,
    }
}

fn is_named_arg(sig: &[SigTok], i: usize) -> bool {
    i.checked_sub(1).and_then(|p| sig.get(p)).is_some_and(|p| matches!(p.kind, K::LParen | K::Comma))
        && sig.get(i.saturating_add(1)).is_some_and(|n| n.kind == K::Colon)
}

fn scan_call_args(src: &str, sig: &[SigTok], lp: usize) -> BTreeSet<String> {
    let (mut args, mut depth, mut i) = (BTreeSet::new(), 1_usize, lp.saturating_add(1));
    while let Some(t) = sig.get(i) {
        match t.kind {
            K::LParen | K::LBracket | K::LBrace => depth = depth.saturating_add(1),
            K::RParen | K::RBracket | K::RBrace => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    break;
                }
            }
            K::Ident if depth == 1 && is_named_arg(sig, i) => {
                args.insert(text(src, t.start, t.end).to_owned());
            }
            _ => {}
        }
        i = i.saturating_add(1);
    }
    args
}

fn collect_param_aliases(src: &str, sig: &[SigTok], edits: &mut Vec<TextEdit>) {
    let mut stack: Vec<Delim> = Vec::new();
    for (i, cur) in sig.iter().enumerate() {
        match cur.kind {
            K::LParen => {
        let not_method = i.checked_sub(2).and_then(|p| sig.get(p)).is_none_or(|p| p.kind != K::Dot);
        let callee = i.checked_sub(1).and_then(|p| sig.get(p)).filter(|p| not_method && p.kind == K::Ident).map(|p| text(src, p.start, p.end)).filter(|n| matches!(*n, "cylinder" | "tube" | "cone" | "block" | "fillet" | "Arc" | "Open"));
        stack.push(match callee {
            Some(name) => Delim::Call { callee: name.to_owned(), existing: scan_call_args(src, sig, i) },
            None => Delim::Other,
        });
            }
            K::LBracket | K::LBrace => stack.push(Delim::Other),
            K::RParen | K::RBracket | K::RBrace => { let _ = stack.pop(); }
            K::Ident if !cur.in_use && is_named_arg(sig, i) => {
                if let Some(Delim::Call { callee, existing }) = stack.last_mut()
                    && let Some(target) = alias_for(callee, text(src, cur.start, cur.end))
                    && !existing.contains(target)
                {
                    existing.insert(target.to_owned());
                    edits.push(TextEdit { start: cur.start, end: cur.end, replacement: target.to_owned(), pass: "param-alias" });
                }
            }
            _ => {}
        }
    }
}

fn line_bounds(src: &str, pos: usize) -> (usize, usize, usize) {
    let b = src.as_bytes();
    let mut s = pos.min(b.len());
    while s > 0 && b.get(s.saturating_sub(1)) != Some(&b'\n') {
        s = s.saturating_sub(1);
    }
    let mut e = pos.min(b.len());
    while b.get(e).is_some_and(|&c| c != b'\n') {
        e = e.saturating_add(1);
    }
    let e_nl = if b.get(e) == Some(&b'\n') { e.saturating_add(1) } else { e };
    (s, e, e_nl)
}

fn collect_dedup_uses(src: &str, tokens: &[Token], edits: &mut Vec<TextEdit>) {
    let (mut seen, mut braces, mut at_start) = (BTreeSet::new(), 0_usize, true);
    for t in tokens {
        match t.kind {
            K::Eof => break,
            K::Newline => at_start = true,
            K::Whitespace => {}
            K::LBrace => { braces = braces.saturating_add(1); at_start = false; }
            K::RBrace => { braces = braces.saturating_sub(1); at_start = false; }
            K::Use if braces == 0 && at_start => {
                at_start = false;
                let (ls, le, le_nl) = line_bounds(src, s_pos(t));
                let key = text(src, ls, le).trim().to_owned();
                if key.is_empty() || (key.contains('{') && !key.contains('}')) {
                    continue;
                }
                if !seen.insert(key) {
                    let (ds, de) = if le_nl > le || ls == 0 { (ls, le_nl) } else { (ls.saturating_sub(1), le) };
                    edits.push(TextEdit { start: ds, end: de, replacement: String::new(), pass: "dedup-use" });
                }
            }
            _ => at_start = false,
        }
    }
}

fn existing_imports(src: &str, sig: &[SigTok]) -> (BTreeSet<String>, BTreeSet<String>) {
    let (mut imported, mut wild, mut i) = (BTreeSet::new(), BTreeSet::new(), 0_usize);
    while let Some(tok) = sig.get(i) {
        if tok.kind != K::Use {
            i = i.saturating_add(1);
            continue;
        }
        let (mut cur, mut parts, mut braced) = (i.saturating_add(1), Vec::new(), false);
        while let Some(t) = sig.get(cur) {
            if !t.in_use {
                break;
            }
            match t.kind {
                K::Ident => { parts.push(text(src, t.start, t.end)); cur = cur.saturating_add(1); }
                K::Dot => cur = cur.saturating_add(1),
                K::Star => { wild.insert(parts.join(".")); cur = cur.saturating_add(1); break; }
                K::LBrace => {
                    braced = true;
                    cur = cur.saturating_add(1);
                    while let Some(it) = sig.get(cur) {
                        if !it.in_use || it.kind == K::RBrace { cur = cur.saturating_add(1); break; }
                        if it.kind == K::Ident {
                            let name = text(src, it.start, it.end);
                            if name == "as"
                                && let Some(al) = sig.get(cur.saturating_add(1)).filter(|a| a.kind == K::Ident)
                            {
                                imported.insert(text(src, al.start, al.end).to_owned());
                                cur = cur.saturating_add(2);
                                continue;
                            }
                            imported.insert(name.to_owned());
                        } else if it.kind == K::Star {
                            wild.insert(parts.join("."));
                        }
                        cur = cur.saturating_add(1);
                    }
                    break;
                }
                _ => break,
            }
        }
        if !braced && let Some(last) = parts.last() {
            imported.insert((*last).to_owned());
        }
        i = cur.max(i.saturating_add(1));
    }
    (imported, wild)
}

fn local_defs(src: &str, sig: &[SigTok]) -> BTreeSet<String> {
    sig.iter()
        .enumerate()
        .filter_map(|(i, t)| {
            is_decl(t.kind)
                .then(|| sig.get(i.saturating_add(1)))
                .flatten()
                .filter(|n| n.kind == K::Ident)
                .map(|n| text(src, n.start, n.end).to_owned())
        })
        .collect()
}

fn insert_offset(src: &str, tokens: &[Token]) -> usize {
    let mut off = 0_usize;
    for t in tokens {
        if matches!(t.kind, K::InnerDocComment | K::Whitespace | K::Newline) {
            off = e_pos(t);
        } else {
            break;
        }
    }
    off.min(src.len())
}

fn collect_auto_imports(src: &str, tokens: &[Token], sig: &[SigTok], edits: &mut Vec<TextEdit>) {
    let (imported, wild) = existing_imports(src, sig);
    let defs = local_defs(src, sig);
    let mut missing: BTreeMap<&'static str, BTreeSet<&'static str>> = BTreeMap::new();
    for (i, cur) in sig.iter().enumerate() {
        if cur.in_use || cur.kind != K::Ident {
            continue;
        }
        let name = text(src, cur.start, cur.end);
        let Some(&(sym, m)) = AUTO_IMPORTS.iter().find(|(s, _)| *s == name) else { continue };
        if imported.contains(name) || wild.contains(m) || defs.contains(name) {
            continue;
        }
        let prev_bad = i.checked_sub(1).and_then(|p| sig.get(p)).is_some_and(|p| {
            is_decl(p.kind) || matches!(p.kind, K::Dot | K::Let | K::Pub | K::Use)
        });
        let Some(next) = sig.get(i.saturating_add(1)) else { continue };
        let is_call = if upper(name) { matches!(next.kind, K::LBrace | K::LParen) } else { next.kind == K::LParen };
        if !prev_bad && is_call {
            missing.entry(m).or_default().insert(sym);
        }
    }
    if missing.is_empty() {
        return;
    }
    let pos = insert_offset(src, tokens);
    let mut block = String::new();
    for (m, syms) in missing {
        let list: Vec<&str> = syms.into_iter().collect();
        block.push_str(&format!("use {m}.{{{}}}\n", list.join(", ")));
    }
    if pos > 0 && !src.get(..pos).is_some_and(|s| s.ends_with('\n')) {
        block.insert(0, '\n');
    }
    let tail = src.get(pos..).unwrap_or("");
    if !tail.is_empty() && !tail.starts_with("use ") && !tail.starts_with('\n') {
        block.push('\n');
    }
    edits.push(TextEdit { start: pos, end: pos, replacement: block, pass: "auto-import" });
}

fn apply_edits(src: &str, mut edits: Vec<TextEdit>) -> (String, Vec<(&'static str, usize)>) {
    edits.sort_by(|a, b| a.start.cmp(&b.start).then_with(|| a.end.cmp(&b.end)));
    let (mut out, mut cursor) = (String::with_capacity(src.len()), 0_usize);
    let mut counts: BTreeMap<&'static str, usize> = BTreeMap::new();
    for e in edits {
        if e.start < cursor || e.end < e.start || e.end > src.len() || !src.is_char_boundary(e.start) || !src.is_char_boundary(e.end) || src.get(e.start..e.end) == Some(e.replacement.as_str()) {
            continue;
        }
        if let Some(chunk) = src.get(cursor..e.start) {
            out.push_str(chunk);
        }
        out.push_str(&e.replacement);
        cursor = e.end;
        let slot = counts.entry(e.pass).or_insert(0);
        *slot = slot.saturating_add(1);
    }
    if let Some(tail) = src.get(cursor..) {
        out.push_str(tail);
    }
    (out, counts.into_iter().collect())
}
