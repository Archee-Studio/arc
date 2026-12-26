use super::{AuditFinding, AuditRule, push};

const fn audit_table() -> [u8; 256] {
    let mut t = [0u8; 256];
    t[116] = 1;
    t[84] = 1;
    t[102] = 1;
    t[70] = 1;
    t[78] = 1;
    t[63] = 2;
    t[35] = 4;
    t[76] = 8;
    t[85] = 8;
    t[92] = 8;
    t[33] = 8;
    t[114] = 16;
    t[115] = 32;
    t[83] = 32;
    t[99] = 32;
    t[67] = 32;
    t[68] = 64;
    t[0xC3] = 128;
    t[0xC4] = 128;
    t[0xC6] = 128;
    t[0xE1] = 128;
    t
}

const AUDIT_TRIG: [u8; 256] = audit_table();

#[derive(Clone, Copy)]
enum Case {
    Fold,
    Exact,
}

struct ScanCtx<'a> {
    text: &'a str,
    bytes: &'a [u8],
    lang: &'a str,
    loc: &'a str,
    found: u32,
    out: &'a mut Vec<AuditFinding>,
}

impl ScanCtx<'_> {
    fn emit(&mut self, bit: u32, rule: AuditRule, msg: impl Into<String>) {
        self.found |= bit;
        push(self.out, rule, self.loc, msg);
    }

    fn check_dir(&mut self, i: usize, pat: &[u8], bit: u32) {
        if (self.found & bit) != 0 || !starts_ci(self.bytes, i, pat) {
            return;
        }
        self.found |= bit;
        if let Some(tok) = color_after(self.text, i + pat.len()) {
            push(
                self.out,
                AuditRule::MonochromeCompliance,
                self.loc,
                format!("non-monochrome color `{tok}`"),
            );
        }
    }

    fn scan_t_f_n(&mut self, i: usize, b: u8) {
        if b == b't' || b == b'T' {
            if (self.found & (1 << 0)) == 0 && eq_word_token(self.text, i, b"todo", Case::Fold) {
                self.emit(
                    1 << 0,
                    AuditRule::Placeholders,
                    "unresolved placeholder `TODO`",
                );
            } else if (self.found & (1 << 1)) == 0
                && eq_word_token(self.text, i, b"tbd", Case::Fold)
            {
                self.emit(
                    1 << 1,
                    AuditRule::Placeholders,
                    "unresolved placeholder `TBD`",
                );
            } else if (self.found & (1 << 4)) == 0 && starts_exact(self.bytes, i, b"typst error:") {
                self.emit(
                    1 << 4,
                    AuditRule::MarkupErrors,
                    "raw markup error `typst error:`",
                );
            }
        } else if b == b'f' || b == b'F' {
            if (self.found & (1 << 2)) == 0 && eq_word_token(self.text, i, b"fixme", Case::Fold) {
                self.emit(
                    1 << 2,
                    AuditRule::Placeholders,
                    "unresolved placeholder `FIXME`",
                );
            }
            self.check_dir(i, b"fill:", 1 << 14);
        } else if (self.found & (1 << 3)) == 0 && eq_word_token(self.text, i, b"NaN", Case::Exact) {
            self.emit(
                1 << 3,
                AuditRule::Placeholders,
                "unresolved NaN/??? placeholder",
            );
        }
    }

    fn scan_markup_head(&mut self, i: usize, b: u8) {
        if b == b'L' {
            if (self.found & (1 << 5)) == 0 && starts_exact(self.bytes, i, b"LaTeX Error:") {
                self.emit(
                    1 << 5,
                    AuditRule::MarkupErrors,
                    "raw markup error `LaTeX Error:`",
                );
            }
            if self.lang == "vi" {
                if (self.found & (1 << 11)) == 0 && starts_exact(self.bytes, i, b"List of tables") {
                    self.emit(
                        1 << 11,
                        AuditRule::LanguageDrift,
                        "untranslated heading `List of tables`",
                    );
                } else if (self.found & (1 << 12)) == 0
                    && starts_exact(self.bytes, i, b"List of figures")
                {
                    self.emit(
                        1 << 12,
                        AuditRule::LanguageDrift,
                        "untranslated heading `List of figures`",
                    );
                }
            }
        } else if b == b'U' {
            if (self.found & (1 << 6)) == 0
                && starts_exact(self.bytes, i, b"Undefined control sequence")
            {
                self.emit(
                    1 << 6,
                    AuditRule::MarkupErrors,
                    "raw markup error `Undefined control sequence`",
                );
            }
        } else if b == b'\\' {
            if (self.found & (1 << 7)) == 0 && starts_exact(self.bytes, i, b"\\undefined") {
                self.emit(
                    1 << 7,
                    AuditRule::MarkupErrors,
                    "raw markup error `\\undefined`",
                );
            }
            self.check_dir(i, b"\\color{", 1 << 17);
            self.check_dir(i, b"\\textcolor{", 1 << 18);
        } else if b == b'!'
            && (self.found & (1 << 9)) == 0
            && starts_exact(self.bytes, i, b"! Missing ")
        {
            self.emit(
                1 << 9,
                AuditRule::MarkupErrors,
                "raw markup error `! Missing `",
            );
        }
    }

    fn scan_hash(&mut self, i: usize) {
        if (self.found & (1 << 8)) == 0 && starts_exact(self.bytes, i, b"#panic(") {
            self.emit(
                1 << 8,
                AuditRule::MarkupErrors,
                "raw markup error `#panic(`",
            );
        }
        if let Some(hex) = self.text.get(i + 1..i + 7)
            && hex.bytes().all(|b| b.is_ascii_hexdigit())
            && self.bytes.get(i + 7).is_none_or(|b| !b.is_ascii_hexdigit())
            && let (Some(r), Some(g), Some(bl)) = (hex.get(0..2), hex.get(2..4), hex.get(4..6))
            && !(r.eq_ignore_ascii_case(g) && g.eq_ignore_ascii_case(bl))
        {
            push(
                self.out,
                AuditRule::MonochromeCompliance,
                self.loc,
                format!("non-monochrome hex `#{hex}`"),
            );
        }
    }

    fn scan_rgb(&mut self, i: usize) {
        if (self.found & (1 << 13)) != 0 || !starts_exact(self.bytes, i, b"rgb(") {
            return;
        }
        if let Some(rest) = self.text.get(i + 4..)
            && let Some(end) = rest.find(')')
            && let Some(inner) = rest.get(..end)
        {
            let mut parts = inner.split(',').map(str::trim);
            if let (Some(r), Some(g), Some(b)) = (parts.next(), parts.next(), parts.next())
                && !(r == g && g == b)
            {
                self.found |= 1 << 13;
                push(
                    self.out,
                    AuditRule::MonochromeCompliance,
                    self.loc,
                    format!("non-monochrome `rgb({inner})`"),
                );
            }
        }
    }

    fn scan_mask(&mut self, i: usize, b: u8, mask: u8) {
        if (mask & 1) != 0 {
            self.scan_t_f_n(i, b);
        } else if (mask & 2) != 0 {
            if (self.found & (1 << 3)) == 0
                && self.bytes.get(i + 1) == Some(&b'?')
                && self.bytes.get(i + 2) == Some(&b'?')
            {
                self.emit(
                    1 << 3,
                    AuditRule::Placeholders,
                    "unresolved NaN/??? placeholder",
                );
            }
        } else if (mask & 4) != 0 {
            self.scan_hash(i);
        } else if (mask & 8) != 0 {
            self.scan_markup_head(i, b);
        } else if (mask & 16) != 0 {
            self.scan_rgb(i);
        } else if (mask & 32) != 0 {
            self.check_dir(i, b"stroke:", 1 << 15);
            self.check_dir(i, b"color:", 1 << 16);
        } else if (mask & 64) != 0 {
            if self.lang == "vi"
                && (self.found & (1 << 10)) == 0
                && starts_exact(self.bytes, i, b"Design report")
            {
                self.emit(
                    1 << 10,
                    AuditRule::LanguageDrift,
                    "untranslated heading `Design report`",
                );
            }
        } else if (mask & 128) != 0
            && self.lang == "en"
            && (self.found & (1 << 19)) == 0
            && let Some(ch) = self.text.get(i..).and_then(|s| s.chars().next())
            && is_vi_char(ch)
        {
            self.emit(
                1 << 19,
                AuditRule::LanguageDrift,
                "Vietnamese diacritics in English report",
            );
        }
    }
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn eq_word_token(text: &str, pos: usize, pat: &[u8], case: Case) -> bool {
    let bytes = text.as_bytes();
    let end = pos + pat.len();
    let Some(slice) = bytes.get(pos..end) else {
        return false;
    };
    let ok = match case {
        Case::Fold => slice.eq_ignore_ascii_case(pat),
        Case::Exact => slice == pat,
    };
    if !ok {
        return false;
    }
    let ok_l = pos == 0
        || text
            .get(..pos)
            .and_then(|s| s.chars().next_back())
            .is_none_or(|c| !is_word_char(c));
    let ok_r = end == bytes.len()
        || text
            .get(end..)
            .and_then(|s| s.chars().next())
            .is_none_or(|c| !is_word_char(c));
    ok_l && ok_r
}

fn starts_ci(bytes: &[u8], pos: usize, pat: &[u8]) -> bool {
    bytes
        .get(pos..pos + pat.len())
        .is_some_and(|s| s.eq_ignore_ascii_case(pat))
}

fn starts_exact(bytes: &[u8], pos: usize, pat: &[u8]) -> bool {
    bytes.get(pos..pos + pat.len()).is_some_and(|s| s == pat)
}

fn is_named_color(tok: &[u8]) -> bool {
    matches!(tok.len(), 3..=7)
        && (tok.eq_ignore_ascii_case(b"red")
            || tok.eq_ignore_ascii_case(b"blue")
            || tok.eq_ignore_ascii_case(b"green")
            || tok.eq_ignore_ascii_case(b"yellow")
            || tok.eq_ignore_ascii_case(b"orange")
            || tok.eq_ignore_ascii_case(b"purple")
            || tok.eq_ignore_ascii_case(b"cyan")
            || tok.eq_ignore_ascii_case(b"magenta"))
}

fn color_after(text: &str, pos: usize) -> Option<&str> {
    let tail = text.get(pos..)?.trim_start();
    let len = tail
        .bytes()
        .position(|b| !b.is_ascii_alphabetic())
        .unwrap_or(tail.len());
    let tok = tail.get(..len)?;
    is_named_color(tok.as_bytes()).then_some(tok)
}

fn is_vi_char(c: char) -> bool {
    matches!(
        c,
        '\u{0102}'
            | '\u{0103}'
            | '\u{0110}'
            | '\u{0111}'
            | '\u{01A0}'
            | '\u{01A1}'
            | '\u{01AF}'
            | '\u{01B0}'
            | '\u{00C2}'
            | '\u{00E2}'
            | '\u{00CA}'
            | '\u{00EA}'
            | '\u{00D4}'
            | '\u{00F4}'
            | '\u{1EA0}'..='\u{1EF9}'
    )
}

pub(super) fn check_text(text: &str, lang: &str, loc: &str, out: &mut Vec<AuditFinding>) {
    let mut ctx = ScanCtx {
        text,
        bytes: text.as_bytes(),
        lang,
        loc,
        found: 0,
        out,
    };
    for (i, &b) in ctx.bytes.iter().enumerate() {
        let mask = AUDIT_TRIG.get(usize::from(b)).copied().unwrap_or(0);
        if mask != 0 {
            ctx.scan_mask(i, b, mask);
        }
    }
}

pub(super) fn check_placeholders(text: &str, loc: &str, out: &mut Vec<AuditFinding>) {
    let bytes = text.as_bytes();
    let mut ctx = ScanCtx {
        text,
        bytes,
        lang: "",
        loc,
        found: 0,
        out,
    };
    for (i, &b) in bytes.iter().enumerate() {
        let mask = AUDIT_TRIG.get(usize::from(b)).copied().unwrap_or(0);
        if (mask & 1) != 0 {
            if (b == b't' || b == b'T')
                && (ctx.found & 1) == 0
                && eq_word_token(text, i, b"todo", Case::Fold)
            {
                ctx.emit(1, AuditRule::Placeholders, "unresolved placeholder `TODO`");
            } else if (b == b't' || b == b'T')
                && (ctx.found & 2) == 0
                && eq_word_token(text, i, b"tbd", Case::Fold)
            {
                ctx.emit(2, AuditRule::Placeholders, "unresolved placeholder `TBD`");
            } else if (b == b'f' || b == b'F')
                && (ctx.found & 4) == 0
                && eq_word_token(text, i, b"fixme", Case::Fold)
            {
                ctx.emit(4, AuditRule::Placeholders, "unresolved placeholder `FIXME`");
            } else if b == b'N'
                && (ctx.found & 8) == 0
                && eq_word_token(text, i, b"NaN", Case::Exact)
            {
                ctx.emit(8, AuditRule::Placeholders, "unresolved NaN/??? placeholder");
            }
        } else if (mask & 2) != 0
            && (ctx.found & 8) == 0
            && bytes.get(i + 1) == Some(&b'?')
            && bytes.get(i + 2) == Some(&b'?')
        {
            ctx.emit(8, AuditRule::Placeholders, "unresolved NaN/??? placeholder");
        }
    }
}
