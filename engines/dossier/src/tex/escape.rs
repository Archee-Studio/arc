use super::super::piece::Math;
use super::super::sign::{PRIME, greek};

const fn tex_table() -> [bool; 256] {
    let mut t = [false; 256];
    t[92] = true;
    t[123] = true;
    t[125] = true;
    t[36] = true;
    t[38] = true;
    t[35] = true;
    t[95] = true;
    t[37] = true;
    t[94] = true;
    t[126] = true;
    t[10] = true;
    t[13] = true;
    t[0xE2] = true;
    t
}

const TEX_SPECIAL: [bool; 256] = tex_table();

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum FracStyle {
    Display,
    Inline,
}

fn flush_slice(out: &mut String, text: &str, start: usize, end: usize) {
    if end > start
        && let Some(head) = text.get(start..end)
    {
        out.push_str(head);
    }
}

fn write_e2(out: &mut String, text: &str, bytes: &[u8], i: usize, start: &mut usize) -> usize {
    if bytes.get(i + 1) != Some(&0x81) {
        return 3;
    }
    let Some(&c) = bytes.get(i + 2) else {
        return 3;
    };
    if !(c == 0xA0 || c == 0xB0 || (0xB4..=0xB9).contains(&c) || c == 0xBA || c == 0xBB) {
        return 3;
    }
    flush_slice(out, text, *start, i);
    match c {
        0xA0 => {}
        0xBB => out.push_str("\\textsuperscript{\\textminus}"),
        0xBA => out.push_str("\\textsuperscript{+}"),
        0xB0 => out.push_str("\\textsuperscript{0}"),
        d => {
            out.push_str("\\textsuperscript{");
            if let Some(digit) = char::from_digit(u32::from(d - 0xB0), 10) {
                out.push(digit);
            }
            out.push('}');
        }
    }
    *start = i + 3;
    3
}

pub(super) fn write_said(out: &mut String, text: &str) {
    let bytes = text.as_bytes();
    out.reserve(bytes.len());
    let mut start = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        let Some(&b) = bytes.get(i) else {
            break;
        };
        if !TEX_SPECIAL.get(usize::from(b)).copied().unwrap_or(false) {
            i += 1;
            continue;
        }
        if b == 0xE2 {
            i += write_e2(out, text, bytes, i, &mut start);
            continue;
        }
        flush_slice(out, text, start, i);
        match b {
            b'\\' => out.push_str("\\textbackslash{}"),
            b'^' => out.push_str("\\textasciicircum{}"),
            b'~' => out.push_str("\\textasciitilde{}"),
            b'\n' => out.push_str("\\\\\n"),
            b'\r' => {}
            other => {
                out.push('\\');
                out.push(char::from(other));
            }
        }
        i += 1;
        start = i;
    }
    if start < bytes.len()
        && let Some(tail) = text.get(start..)
    {
        out.push_str(tail);
    }
}

#[cfg(test)]
pub(super) fn said(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    write_said(&mut out, text);
    out
}

pub(super) fn push_usize(out: &mut String, mut value: usize) {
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
    if let Some(letter) = greek(text) {
        out.push(letter);
        return;
    }
    let mut all = text.chars();
    let one = all.next().is_some_and(char::is_alphabetic) && all.next().is_none();
    if one {
        out.push_str(text);
    } else {
        out.push_str("\\mathrm{");
        write_said(out, text);
        out.push('}');
    }
}

pub(super) fn write_mark(out: &mut String, mark: char) {
    match mark {
        '\u{b7}' => out.push_str("\\cdot "),
        '\u{2212}' => out.push('-'),
        '\u{2264}' => out.push_str("\\le "),
        '\u{2265}' => out.push_str("\\ge "),
        '\u{2260}' => out.push_str("\\ne "),
        '\u{ac}' => out.push_str("\\neg "),
        '\u{2228}' => out.push_str("\\lor "),
        '\u{2227}' => out.push_str("\\land "),
        '\\' => out.push_str("\\backslash "),
        '^' => out.push_str("\\textasciicircum{}"),
        '~' => out.push_str("\\textasciitilde{}"),
        '{' | '}' | '%' | '#' | '&' | '$' | '_' => {
            out.push('\\');
            out.push(mark);
        }
        other => out.push(other),
    }
}

fn write_close(out: &mut String, mark: char) {
    match mark {
        '\u{2308}' => out.push_str("\\lceil"),
        '\u{2309}' => out.push_str("\\rceil"),
        '\u{230a}' => out.push_str("\\lfloor"),
        '\u{230b}' => out.push_str("\\rfloor"),
        '{' | '}' => {
            out.push('\\');
            out.push(mark);
        }
        other => out.push(other),
    }
}

pub(super) fn write_math(out: &mut String, one: &Math, style: FracStyle) {
    match one {
        Math::Text(text) => {
            out.push_str("\\text{");
            write_said(out, text);
            out.push('}');
        }
        Math::Amount(number, unit) => {
            out.push_str("\\text{");
            write_said(out, number);
            if unit.is_empty() {
                out.push('}');
            } else {
                out.push_str("}\\,\\text{");
                write_said(out, unit);
                out.push('}');
            }
        }
        Math::Sign(base, subs) => {
            write_letters(out, base);
            if !subs.is_empty() {
                out.push_str("_{");
                for (at, sub) in subs.iter().enumerate() {
                    if at > 0 {
                        out.push_str("{,}");
                    }
                    write_letters(out, sub);
                }
                out.push('}');
            }
        }
        Math::Mark(one) => write_mark(out, *one),
        Math::Row(many) => {
            for (at, item) in many.iter().enumerate() {
                if at > 0 {
                    out.push(' ');
                }
                write_math(out, item, style);
            }
        }
        Math::Over(a, b) => {
            let cmd = match style {
                FracStyle::Display => "\\dfrac{",
                FracStyle::Inline => "\\tfrac{",
            };
            out.push_str(cmd);
            write_math(out, a, style);
            out.push_str("}{");
            write_math(out, b, style);
            out.push('}');
        }
        Math::Power(a, b) => {
            out.push('{');
            write_math(out, a, style);
            out.push_str("}^{");
            write_math(out, b, FracStyle::Inline);
            out.push('}');
        }
        Math::Root(one) => {
            out.push_str("\\sqrt{");
            write_math(out, one, style);
            out.push('}');
        }
        Math::Wrap(open, one, shut) => {
            out.push_str("\\left");
            write_close(out, *open);
            out.push(' ');
            write_math(out, one, style);
            out.push_str(" \\right");
            write_close(out, *shut);
        }
        Math::Call(name, many) => {
            out.push_str("\\mathrm{");
            write_said(out, name);
            out.push_str("}\\left( ");
            for (at, item) in many.iter().enumerate() {
                if at > 0 {
                    out.push_str(";\\ ");
                }
                write_math(out, item, FracStyle::Inline);
            }
            out.push_str(" \\right)");
        }
    }
}
