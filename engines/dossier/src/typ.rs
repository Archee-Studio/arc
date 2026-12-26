use std::fmt::Write as _;

use super::piece::{
    Cell, Check, Choice, HEAD, Math, Paper, Piece, Role, Run, Step, TAIL, Table, broken,
};
use super::sign::{GREEK, PRIME};

const LOOK: &str = include_str!("look.typ");

fn push_usize(out: &mut String, mut value: usize) {
    let mut buf = [0u8; 20];
    let mut len = 0usize;
    for slot in buf.iter_mut().rev() {
        *slot = b'0' + u8::try_from(value % 10).unwrap_or(0);
        value /= 10;
        len += 1;
        if value == 0 {
            break;
        }
    }
    if let Some(tail) = buf.get(20 - len..)
        && let Ok(text) = std::str::from_utf8(tail)
    {
        out.push_str(text);
    }
}

pub(super) fn write_said(out: &mut String, text: &str) {
    out.reserve(text.len() + 2);
    out.push('"');
    let mut rest = text;
    while let Some(pos) = rest
        .bytes()
        .position(|b| b < 0x20 || matches!(b, b'\\' | b'"' | 0x7f | 0xc2))
    {
        let Some((head, tail)) = rest.split_at_checked(pos) else {
            break;
        };
        out.push_str(head);
        let Some(ch) = tail.chars().next() else {
            break;
        };
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => {
                write!(out, "\\u{{{:x}}}", u32::from(c)).unwrap_or(());
            }
            c => out.push(c),
        }
        let Some(next) = tail.get(ch.len_utf8()..) else {
            out.push('"');
            return;
        };
        rest = next;
    }
    out.push_str(rest);
    out.push('"');
}

#[cfg(test)]
pub(super) fn said(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    write_said(&mut out, text);
    out
}

fn write_letters(out: &mut String, text: &str) {
    let core = text.trim_end_matches(PRIME);
    if core.len() < text.len() {
        let marks = (text.len() - core.len()) / PRIME.len_utf8();
        write_letters(out, core);
        for _ in 0..marks {
            out.push('\'');
        }
        return;
    }
    let mut all = text.chars();
    let one = all.next().is_some_and(char::is_alphabetic) && all.next().is_none();
    if GREEK.contains(&text) || one {
        out.push_str(text);
    } else {
        out.push_str("upright(");
        write_said(out, text);
        out.push(')');
    }
}

pub(super) fn prefix(many: &[Math], at: usize) -> bool {
    let minus = matches!(many.get(at), Some(Math::Mark('-' | '\u{2212}')));
    let before = at.checked_sub(1).and_then(|one| many.get(one));
    minus && (before.is_none() || matches!(before, Some(Math::Mark(_))))
}

#[derive(Clone, Copy)]
enum FracStyle {
    Display,
    Inline,
}

#[derive(Clone, Copy)]
enum Sep {
    Inline,
    Line,
}

fn write_row(out: &mut String, many: &[Math], frac: FracStyle) {
    for (at, one) in many.iter().enumerate() {
        if at > 0 && !prefix(many, at - 1) {
            out.push(' ');
        }
        write_math(out, one, frac);
    }
}

fn write_math(out: &mut String, one: &Math, frac: FracStyle) {
    match one {
        Math::Text(text) => {
            out.push_str("upright(");
            write_said(out, text);
            out.push(')');
        }
        Math::Amount(number, unit) if unit.is_empty() => write_said(out, number),
        Math::Amount(number, unit) => {
            write_said(out, number);
            out.push_str(" thin ");
            write_said(out, unit);
        }
        Math::Sign(base, subs) if subs.is_empty() => write_letters(out, base),
        Math::Sign(base, subs) => {
            write_letters(out, base);
            out.push_str("_(");
            for (at, sub) in subs.iter().enumerate() {
                if at > 0 {
                    out.push(',');
                }
                write_letters(out, sub);
            }
            out.push(')');
        }
        Math::Mark('\u{b7}') => out.push_str("dot"),
        Math::Mark(mark @ ('#' | '$' | '*' | '_' | '\\' | '"' | '<' | '>')) => {
            out.push('\\');
            out.push(*mark);
        }
        Math::Mark(mark) => out.push(*mark),
        Math::Row(many) => write_row(out, many, frac),
        Math::Over(a, b) => {
            out.push_str(match frac {
                FracStyle::Inline => "inline(frac(",
                FracStyle::Display => "display(frac(",
            });
            write_math(out, a, frac);
            out.push_str(", ");
            write_math(out, b, frac);
            out.push_str("))");
        }
        Math::Power(a, b) => {
            write_math(out, a, frac);
            out.push_str("^(");
            write_math(out, b, FracStyle::Inline);
            out.push(')');
        }
        Math::Root(one) => {
            out.push_str("sqrt(");
            write_math(out, one, frac);
            out.push(')');
        }
        Math::Wrap('|', one, _) => {
            out.push_str("abs(");
            write_math(out, one, frac);
            out.push(')');
        }
        Math::Wrap('\u{2308}', one, _) => {
            out.push_str("ceil(");
            write_math(out, one, frac);
            out.push(')');
        }
        Math::Wrap('\u{230a}', one, _) => {
            out.push_str("floor(");
            write_math(out, one, frac);
            out.push(')');
        }
        Math::Wrap(open, one, close) => {
            out.push_str("lr(");
            out.push(*open);
            write_math(out, one, frac);
            out.push(*close);
            out.push(')');
        }
        Math::Call(name, many) => {
            out.push_str("upright(");
            write_said(out, name);
            out.push_str(") lr((");
            for (at, arg) in many.iter().enumerate() {
                if at > 0 {
                    out.push_str("\\; ");
                }
                write_math(out, arg, FracStyle::Inline);
            }
            out.push_str("))");
        }
    }
}

#[cfg(test)]
pub(super) fn math(one: &Math) -> String {
    let mut out = String::new();
    write_math(&mut out, one, FracStyle::Display);
    out
}

fn write_run(out: &mut String, one: &Run) {
    match one {
        Run::Text(text) => {
            out.push('#');
            write_said(out, text);
        }
        Run::Strong(text) => {
            out.push_str("#strong(");
            write_said(out, text);
            out.push(')');
        }
        Run::Code(text) => {
            out.push_str("#raw(");
            write_said(out, text);
            out.push(')');
        }
        Run::Alarm(text) => {
            out.push_str("#alarm(");
            write_said(out, text);
            out.push(')');
        }
        Run::Value(path, text) => {
            out.push_str("#value(");
            write_said(out, path);
            out.push_str(", ");
            write_said(out, text);
            out.push(')');
        }
        Run::Math(Math::Row(many)) if many.is_empty() => {}
        Run::Math(one) => {
            out.push('$');
            write_math(out, one, FracStyle::Display);
            out.push('$');
        }
        Run::Cite(number) => {
            out.push_str("#cite(");
            push_usize(out, *number);
            out.push(')');
        }
    }
}

fn write_runs(out: &mut String, all: &[Run]) {
    for one in all {
        write_run(out, one);
    }
}

fn write_cells(out: &mut String, row: &[Cell]) {
    out.push('(');
    for (at, cell) in row.iter().enumerate() {
        if at > 0 {
            out.push_str(", ");
        }
        out.push('[');
        write_runs(out, cell);
        out.push(']');
    }
    if row.len() == 1 {
        out.push(',');
    }
    out.push(')');
}

fn table(one: &Table, out: &mut String) {
    let role = match one.role {
        Role::Inputs => "inputs",
        Role::Summary => "summary",
        Role::Plain => "plain",
    };
    out.push_str("#sheet(role: \"");
    out.push_str(role);
    out.push_str("\", head: ");
    push_usize(out, HEAD);
    out.push_str(", tail: ");
    push_usize(out, TAIL);
    out.push_str(", number: ");
    write_said(out, &one.number);
    out.push_str(", title: ");
    write_said(out, &one.title);
    out.push_str(", columns: (");
    for (at, &wide) in one.wide.iter().enumerate() {
        if at > 0 {
            out.push_str(", ");
        }
        push_usize(out, usize::from(wide));
    }
    if one.wide.len() == 1 {
        out.push(',');
    }
    out.push_str("), heads: ");
    write_cells(out, &one.heads);
    out.push_str(",\n");
    for row in &one.rows {
        out.push_str("  ");
        write_cells(out, row);
        out.push_str(",\n");
    }
    out.push_str(")\n");
}

fn write_equation(out: &mut String, sign: Option<&Math>, lines: &[Math]) {
    let Some((first, rest)) = lines.split_first() else {
        return;
    };
    let long = broken(sign, lines);
    let (mark, link) = if long {
        ("&=", " \\\n    &= ")
    } else {
        ("=", " = ")
    };
    out.push_str("$ ");
    if let Some(sign) = sign {
        write_math(out, sign, FracStyle::Display);
        out.push(' ');
        out.push_str(mark);
        out.push(' ');
        write_math(out, first, FracStyle::Display);
    } else {
        if long {
            out.push_str("& ");
        }
        write_math(out, first, FracStyle::Display);
    }
    for line in rest {
        out.push_str(link);
        write_math(out, line, FracStyle::Display);
    }
    out.push_str(" $");
}

fn step(one: &Step, out: &mut String) {
    out.push_str("#step(");
    let mut wrote = false;
    let mut sep = |out: &mut String, mode: Sep| {
        if wrote {
            out.push_str(match mode {
                Sep::Inline => ", ",
                Sep::Line => ",\n  ",
            });
        }
        wrote = true;
    };
    for (key, text) in [("title", &one.title), ("why", &one.why)] {
        if !text.is_empty() {
            sep(out, Sep::Inline);
            out.push_str(key);
            out.push_str(": ");
            write_said(out, text);
        }
    }
    if let Some(sign) = &one.sign {
        sep(out, Sep::Inline);
        out.push_str("sign: $");
        write_math(out, sign, FracStyle::Display);
        out.push('$');
    }
    if !one.lines.is_empty() {
        sep(out, Sep::Line);
        out.push_str("formula: ");
        write_equation(out, one.sign.as_ref(), &one.lines);
    }
    if !one.known.is_empty() {
        sep(out, Sep::Line);
        out.push_str("known: (");
        for (at, (sign, text)) in one.known.iter().enumerate() {
            if at > 0 {
                out.push_str(", ");
            }
            out.push_str("($");
            write_math(out, sign, FracStyle::Display);
            out.push_str("$, ");
            write_said(out, text);
            out.push(')');
        }
        if one.known.len() == 1 {
            out.push(',');
        }
        out.push(')');
    }
    out.push_str(")\n");
}

fn write_side(out: &mut String, one: &Math) {
    if matches!(one, Math::Row(many) if many.is_empty()) {
        out.push_str("none");
    } else {
        out.push('$');
        write_math(out, one, FracStyle::Display);
        out.push('$');
    }
}

fn check(one: &Check, out: &mut String) {
    out.push_str("#check(say: ");
    write_said(out, &one.say);
    out.push_str(", left: ");
    write_side(out, &one.left);
    out.push_str(", right: ");
    write_side(out, &one.right);
    out.push_str(", margin: ");
    write_said(out, &one.margin);
    out.push_str(", verdict: ");
    write_said(out, &one.verdict);
    out.push_str(if one.pass {
        ", pass: true)\n"
    } else {
        ", pass: false)\n"
    });
}

fn choice(one: &Choice, out: &mut String) {
    out.push_str("#choice(title: ");
    write_said(out, &one.title);
    out.push_str(", by: [");
    write_runs(out, &one.by);
    out.push(']');
    for (sign, label, text) in &one.rows {
        out.push_str(", ([");
        write_run(out, &Run::Math(sign.clone()));
        out.push_str("], ");
        write_said(out, label);
        out.push_str(", ");
        write_said(out, text);
        out.push(')');
    }
    out.push_str(")\n");
}

fn piece(one: &Piece, out: &mut String) {
    match one {
        Piece::Part(title) => {
            out.push_str("\n#part(");
            write_said(out, title);
            out.push_str(")\n");
        }
        Piece::Chapter(number, title) => {
            out.push_str("\n#chapter(");
            write_said(out, number);
            out.push_str(", ");
            write_said(out, title);
            out.push_str(")\n");
        }
        Piece::Section(number, title) => {
            out.push_str("\n#section(");
            write_said(out, number);
            out.push_str(", ");
            write_said(out, title);
            out.push_str(")\n");
        }
        Piece::Text(text) => {
            write_runs(out, text);
            out.push_str("\n\n");
        }
        Piece::Points(points) => {
            for point in points {
                out.push_str("- ");
                write_runs(out, point);
                out.push('\n');
            }
            out.push('\n');
        }
        Piece::Table(one) => table(one, out),
        Piece::Step(one) => step(one, out),
        Piece::Check(one) => check(one, out),
        Piece::Choice(one) => choice(one, out),
        Piece::Figure {
            number,
            title,
            drawing,
        } => {
            out.push_str("#picture(");
            write_said(out, number);
            out.push_str(", ");
            write_said(out, title);
            out.push_str(", image(bytes(");
            write_said(out, &drawing.svg());
            out.push_str("), format: \"svg\"))\n");
        }
        Piece::Gap(text) => {
            out.push_str("#gap(");
            write_said(out, text);
            out.push_str(")\n");
        }
        Piece::Sources(all) => {
            out.push_str("#sources(");
            for (at, one) in all.iter().enumerate() {
                if at > 0 {
                    out.push_str(", ");
                }
                write_said(out, one);
            }
            out.push_str(")\n");
        }
    }
}

fn write_pairs<'a>(out: &mut String, mut pairs: impl Iterator<Item = (&'a str, &'a str)>) {
    let Some((first_k, first_v)) = pairs.next() else {
        out.push_str("(:)");
        return;
    };
    out.push('(');
    write_said(out, first_k);
    out.push_str(": ");
    write_said(out, first_v);
    for (k, v) in pairs {
        out.push_str(", ");
        write_said(out, k);
        out.push_str(": ");
        write_said(out, v);
    }
    out.push(')');
}

fn write_str_tuple(out: &mut String, items: &[&str]) {
    out.push('(');
    for (at, item) in items.iter().enumerate() {
        if at > 0 {
            out.push_str(", ");
        }
        write_said(out, item);
    }
    if items.len() == 1 {
        out.push(',');
    }
    out.push(')');
}

fn iso_date(raw: &str) -> Option<(u16, u8, u8)> {
    let trimmed = raw.trim();
    let bytes = trimmed.as_bytes();
    if bytes.len() != 10 || bytes.get(4) != Some(&b'-') || bytes.get(7) != Some(&b'-') {
        return None;
    }
    let year: u16 = trimmed.get(0..4)?.parse().ok()?;
    let month: u8 = trimmed.get(5..7)?.parse().ok()?;
    let day: u8 = trimmed.get(8..10)?.parse().ok()?;
    if year == 0 || !(1..=12).contains(&month) || day == 0 {
        return None;
    }
    let leap = (year.is_multiple_of(4) && !year.is_multiple_of(100)) || year.is_multiple_of(400);
    let max_day = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return None,
    };
    (day <= max_day).then_some((year, month, day))
}

fn metadata(paper: &Paper, out: &mut String) {
    let title = &paper.title;
    let mut authors: Vec<&str> = Vec::new();
    for (_, name) in &title.people {
        let name = name.trim();
        if !name.is_empty() && !authors.contains(&name) {
            authors.push(name);
        }
    }
    if authors.is_empty() {
        let org = title.organisation.trim();
        if !org.is_empty() {
            authors.push(org);
        }
    }
    let description = title.about.trim();
    let keywords: Vec<&str> = [
        title.project.trim(),
        title.number.trim(),
        title.revision.trim(),
    ]
    .into_iter()
    .filter(|one| !one.is_empty())
    .collect();
    let date = iso_date(&title.date);
    if authors.is_empty() && description.is_empty() && keywords.is_empty() && date.is_none() {
        return;
    }
    out.push_str("#set document(");
    let mut wrote = false;
    let mut comma = |out: &mut String| {
        if wrote {
            out.push_str(", ");
        }
        wrote = true;
    };
    if !authors.is_empty() {
        comma(out);
        out.push_str("author: ");
        write_str_tuple(out, &authors);
    }
    if !description.is_empty() {
        comma(out);
        out.push_str("description: ");
        write_said(out, description);
    }
    if !keywords.is_empty() {
        comma(out);
        out.push_str("keywords: ");
        write_str_tuple(out, &keywords);
    }
    if let Some((year, month, day)) = date {
        comma(out);
        out.push_str("date: datetime(year: ");
        push_usize(out, usize::from(year));
        out.push_str(", month: ");
        push_usize(out, usize::from(month));
        out.push_str(", day: ");
        push_usize(out, usize::from(day));
        out.push(')');
    }
    out.push_str(")\n");
}

fn data(paper: &Paper, out: &mut String) {
    let title = &paper.title;
    out.push_str("#let data = (\n");
    for (key, text) in [
        ("layout", paper.layout.as_str()),
        ("name", title.name.as_str()),
        ("about", title.about.as_str()),
        ("project", title.project.as_str()),
        ("number", title.number.as_str()),
        ("revision", title.revision.as_str()),
        ("date", title.date.as_str()),
        ("organisation", title.organisation.as_str()),
        ("department", title.department.as_str()),
        ("lang", paper.language.as_str()),
    ] {
        out.push_str("  ");
        out.push_str(key);
        out.push_str(": ");
        write_said(out, text);
        out.push_str(",\n");
    }
    out.push_str("  people: (");
    for (at, (role, name)) in title.people.iter().enumerate() {
        if at > 0 {
            out.push_str(", ");
        }
        out.push('(');
        write_said(out, role);
        out.push_str(", ");
        write_said(out, name);
        out.push(')');
    }
    if title.people.len() == 1 {
        out.push(',');
    }
    out.push_str("),\n  chapters: ");
    out.push_str(if paper.chapters() { "true" } else { "false" });
    out.push_str(",\n  cover: ");
    out.push_str(if paper.cover() { "true" } else { "false" });
    out.push_str(",\n  words: ");
    write_pairs(out, paper.words.iter().map(|(a, b)| (*a, b.as_str())));
    out.push_str(",\n  values: ");
    write_pairs(
        out,
        paper.values.iter().map(|(a, b)| (a.as_str(), b.as_str())),
    );
    out.push_str(",\n)\n\n");
}

fn estimate_bytes(paper: &Paper, look: Option<&str>) -> usize {
    let mut est = LOOK.len() + look.map_or(0, str::len) + 512;
    est += paper.words.len() * 24 + paper.values.len() * 24 + paper.title.people.len() * 32;
    for one in &paper.pieces {
        est += match one {
            Piece::Table(t) => 160 + (t.rows.len() + 1) * t.wide.len().max(1) * 32,
            Piece::Step(s) => 128 + s.lines.len() * 64 + s.known.len() * 48,
            Piece::Points(ps) => 32 + ps.len() * 64,
            Piece::Choice(c) => 128 + c.rows.len() * 64,
            Piece::Figure { .. } => 2048,
            Piece::Sources(s) => 32 + s.len() * 64,
            _ => 96,
        };
    }
    est
}

pub(super) fn write(paper: &Paper, look: Option<&str>) -> String {
    let mut out = String::with_capacity(estimate_bytes(paper, look));
    data(paper, &mut out);
    metadata(paper, &mut out);
    out.push_str(LOOK);
    if let Some(look) = look {
        out.push_str(look);
    }
    out.push_str("\n#show: dossier\n\n");
    for one in &paper.pieces {
        piece(one, &mut out);
    }
    out
}

#[cfg(test)]
#[path = "typ.test.rs"]
mod tests;
