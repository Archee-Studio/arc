use super::write_esc;
use crate::piece::Math;
use crate::sign::{PRIME, greek};

pub(super) fn write_plain(out: &mut String, text: &str) {
    out.push_str("<m:r><m:rPr><m:nor/></m:rPr><m:t xml:space=\"preserve\">");
    write_esc(out, text);
    out.push_str("</m:t></m:r>");
}

fn write_slanted(out: &mut String, text: &str) {
    out.push_str("<m:r><m:t>");
    write_esc(out, text);
    out.push_str("</m:t></m:r>");
}

fn write_slanted_char(out: &mut String, ch: char) {
    let mut buf = [0u8; 4];
    write_slanted(out, ch.encode_utf8(&mut buf));
}

fn write_letters(out: &mut String, text: &str) {
    let core = text.trim_end_matches(PRIME);
    if core.len() < text.len() {
        let marks = (text.len() - core.len()) / PRIME.len_utf8();
        write_letters(out, core);
        out.push_str("<m:r><m:rPr><m:nor/></m:rPr><m:t xml:space=\"preserve\">");
        for _ in 0..marks {
            out.push(PRIME);
        }
        out.push_str("</m:t></m:r>");
        return;
    }
    if let Some(letter) = greek(text) {
        write_slanted_char(out, letter);
        return;
    }
    let mut all = text.chars();
    let one = all.next().is_some_and(char::is_alphabetic) && all.next().is_none();
    if one {
        write_slanted(out, text);
    } else {
        write_plain(out, text);
    }
}

fn write_mark(out: &mut String, one: char) {
    let shown = match one {
        '\u{b7}' => '\u{22c5}',
        other => other,
    };
    write_slanted_char(out, shown);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Bar {
    Stacked,
    Slashed,
}

fn write_fence_open(out: &mut String, open: char, shut: char, gap: Option<char>) {
    let mut buf = [0u8; 4];
    out.push_str("<m:d><m:dPr><m:begChr m:val=\"");
    write_esc(out, open.encode_utf8(&mut buf));
    out.push_str("\"/>");
    if let Some(gap) = gap {
        out.push_str("<m:sepChr m:val=\"");
        out.push(gap);
        out.push_str("\"/>");
    }
    out.push_str("<m:endChr m:val=\"");
    write_esc(out, shut.encode_utf8(&mut buf));
    out.push_str("\"/></m:dPr>");
}

pub(super) fn write_math(out: &mut String, one: &Math, bar: Bar) {
    match one {
        Math::Text(text) => write_plain(out, text),
        Math::Amount(number, unit) => {
            out.push_str("<m:r><m:rPr><m:nor/></m:rPr><m:t xml:space=\"preserve\">");
            write_esc(out, number);
            if !unit.is_empty() {
                out.push('\u{2009}');
                write_esc(out, unit);
            }
            out.push_str("</m:t></m:r>");
        }
        Math::Sign(base, subs) if subs.is_empty() => write_letters(out, base),
        Math::Sign(base, subs) => {
            out.push_str("<m:sSub><m:e>");
            write_letters(out, base);
            out.push_str("</m:e><m:sub>");
            for (at, sub) in subs.iter().enumerate() {
                if at > 0 {
                    write_plain(out, ",");
                }
                write_letters(out, sub);
            }
            out.push_str("</m:sub></m:sSub>");
        }
        Math::Mark(one) => write_mark(out, *one),
        Math::Row(many) => {
            for item in many {
                write_math(out, item, bar);
            }
        }
        Math::Over(a, b) => {
            out.push_str("<m:f>");
            if bar == Bar::Slashed {
                out.push_str("<m:fPr><m:type m:val=\"lin\"/></m:fPr>");
            }
            out.push_str("<m:num>");
            write_math(out, a, bar);
            out.push_str("</m:num><m:den>");
            write_math(out, b, bar);
            out.push_str("</m:den></m:f>");
        }
        Math::Power(a, b) => {
            out.push_str("<m:sSup><m:e>");
            write_math(out, a, bar);
            out.push_str("</m:e><m:sup>");
            write_math(out, b, Bar::Slashed);
            out.push_str("</m:sup></m:sSup>");
        }
        Math::Root(one) => {
            out.push_str("<m:rad><m:radPr><m:degHide m:val=\"1\"/></m:radPr><m:deg/><m:e>");
            write_math(out, one, bar);
            out.push_str("</m:e></m:rad>");
        }
        Math::Wrap(open, one, shut) => {
            write_fence_open(out, *open, *shut, None);
            out.push_str("<m:e>");
            write_math(out, one, bar);
            out.push_str("</m:e></m:d>");
        }
        Math::Call(name, many) => {
            write_plain(out, name);
            write_fence_open(out, '(', ')', Some(';'));
            for item in many {
                out.push_str("<m:e>");
                write_math(out, item, bar);
                out.push_str("</m:e>");
            }
            out.push_str("</m:d>");
        }
    }
}

pub(super) fn write_inline(out: &mut String, one: &Math) {
    out.push_str("<m:oMath>");
    write_math(out, one, Bar::Stacked);
    out.push_str("</m:oMath>");
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Wrap {
    Inline,
    Broken,
}

pub(super) fn write_display_lines(
    out: &mut String,
    sign: Option<&Math>,
    lines: &[Math],
    wrap: Wrap,
) {
    let Some((first, rest)) = lines.split_first() else {
        return;
    };
    out.push_str("<w:p><w:pPr><w:pStyle w:val=\"Formula\"/></w:pPr><m:oMathPara><m:oMathParaPr><m:jc m:val=\"left\"/></m:oMathParaPr><m:oMath>");
    if wrap == Wrap::Broken && !rest.is_empty() {
        out.push_str("<m:eqArr><m:e>");
        write_head(out, sign, first);
        out.push_str("</m:e>");
        for line in rest {
            out.push_str("<m:e>");
            write_plain(out, "= ");
            write_math(out, line, Bar::Stacked);
            out.push_str("</m:e>");
        }
        out.push_str("</m:eqArr>");
    } else {
        write_head(out, sign, first);
        for line in rest {
            write_mark(out, '=');
            write_math(out, line, Bar::Stacked);
        }
    }
    out.push_str("</m:oMath></m:oMathPara></w:p>");
}

fn write_head(out: &mut String, sign: Option<&Math>, first: &Math) {
    if let Some(sign) = sign {
        write_math(out, sign, Bar::Stacked);
        write_mark(out, '=');
    }
    write_math(out, first, Bar::Stacked);
}
