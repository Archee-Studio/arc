#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Face {
    Plain,
    Old,
    OldHigh,
    Sign,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Side {
    Left,
    Middle,
    Right,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Style {
    pub(super) height: f64,
    pub(super) wide: f64,
    pub(super) lean: f64,
    pub(super) under: bool,
    pub(super) over: bool,
    pub(super) face: Face,
}

#[derive(Clone, Debug)]
pub(super) enum Piece {
    Run(String, Style),
    Stack(String, String, char, Style),
    Side(Option<Side>),
    Break,
}

const OLD: &str = "µ¶·¸¹¨»¼½¾Æ©ÇÈÉÊË®ÌÎÏÐÑªÒÓÔÕÖ×ØÜÝÞßáâãä«åæçèé¬êëìíîïñòóô\u{ad}õö÷øùúûüýþ¡¢£¤¥¦§";
const NEW: &str = "àảãáạăằẳẵắặâầẩẫấậđèẻẽéẹêềểễếệìỉĩíịòỏõóọôồổỗốộơờởỡớợùủũúụưừửữứựỳỷỹýỵĂÂÊÔƠƯĐ";

pub(super) fn face(font: &str) -> Face {
    let font = font.to_ascii_lowercase();
    if font.contains("gdt") {
        Face::Sign
    } else if let Some(name) = font.strip_prefix(".vn") {
        let name = name.trim_end_matches(".ttf");
        if name.ends_with('h') {
            Face::OldHigh
        } else {
            Face::Old
        }
    } else {
        Face::Plain
    }
}

pub(super) fn read(text: &str, face: Face) -> String {
    if !matches!(face, Face::Old | Face::OldHigh) {
        return text.to_owned();
    }
    let letters = text.chars().map(|letter| {
        OLD.chars()
            .zip(NEW.chars())
            .find(|(old, _)| *old == letter)
            .map_or(letter, |(_, new)| new)
    });
    let out: String = letters.collect();
    if face == Face::OldHigh {
        out.to_uppercase()
    } else {
        out
    }
}

fn coded(rest: &str) -> Option<(char, usize)> {
    let digits = rest.get(..4)?;
    let code = u32::from_str_radix(digits, 16).ok()?;
    Some((char::from_u32(code)?, 4))
}

pub(super) fn line(text: &str, style: Style) -> Vec<Piece> {
    let mut style = style;
    let mut out = Vec::new();
    let mut run = String::new();
    let mut rest = text;
    let mut push = |run: &mut String, style: Style| {
        if !run.is_empty() {
            out.push(Piece::Run(read(run, style.face), style));
            run.clear();
        }
    };
    while let Some(letter) = rest.chars().next() {
        if let Some(after) = rest.strip_prefix("%%") {
            let code = after.chars().next().map(|c| c.to_ascii_lowercase());
            let known = match code {
                Some('c') => Some('\u{d8}'),
                Some('d') => Some('\u{b0}'),
                Some('p') => Some('\u{b1}'),
                Some('%') => Some('%'),
                _ => None,
            };
            if let Some(known) = known {
                run.push(known);
                rest = after.get(1..).unwrap_or_default();
                continue;
            }
            if let Some(mark @ ('u' | 'o' | 'k')) = code {
                push(&mut run, style);
                match mark {
                    'u' => style.under = !style.under,
                    'o' => style.over = !style.over,
                    _ => {}
                }
                rest = after.get(1..).unwrap_or_default();
                continue;
            }
            let number = after.get(..3).and_then(|code| code.parse::<u8>().ok());
            if let Some(number) = number {
                run.push(char::from(number));
                rest = after.get(3..).unwrap_or_default();
                continue;
            }
        }
        let after = rest
            .strip_prefix("\\U+")
            .and_then(|after| coded(after).map(|(letter, long)| (letter, after.get(long..))));
        if let Some((letter, after)) = after {
            run.push(letter);
            rest = after.unwrap_or_default();
            continue;
        }
        run.push(letter);
        rest = rest.get(letter.len_utf8()..).unwrap_or_default();
    }
    push(&mut run, style);
    out
}

fn stack(body: &str, style: Style) -> Piece {
    let mut cut = None;
    let mut letters = body.char_indices();
    while let Some((at, letter)) = letters.next() {
        match letter {
            '\\' => {
                letters.next();
            }
            '^' | '/' | '#' => {
                cut = Some((at, letter));
                break;
            }
            _ => {}
        }
    }
    let (upper, lower, kind) = match cut {
        Some((at, kind)) => (
            body.get(..at).unwrap_or_default(),
            body.get(at + kind.len_utf8()..).unwrap_or_default(),
            kind,
        ),
        None => (body, "", '^'),
    };
    Piece::Stack(side(upper, style), side(lower, style), kind, style)
}

fn side(raw: &str, style: Style) -> String {
    let mut out = String::new();
    let mut plain = String::new();
    let flush = |plain: &mut String, out: &mut String| {
        for piece in line(plain, style) {
            if let Piece::Run(text, _) = piece {
                out.push_str(&text);
            }
        }
        plain.clear();
    };
    let mut letters = raw.trim_matches(' ').chars();
    while let Some(letter) = letters.next() {
        if letter != '\\' {
            plain.push(letter);
            continue;
        }
        match letters.next() {
            Some('U') => plain.push_str("\\U"),
            Some(escaped) => {
                flush(&mut plain, &mut out);
                out.push(if escaped == '~' { '\u{a0}' } else { escaped });
            }
            None => {}
        }
    }
    flush(&mut plain, &mut out);
    out
}

struct Reader<'t> {
    rest: &'t str,
    style: Style,
    kept: Vec<Style>,
    run: String,
    out: Vec<Piece>,
}

impl Reader<'_> {
    fn push(&mut self) {
        let run = std::mem::take(&mut self.run);
        self.out.extend(line(&run, self.style));
    }

    fn value(&mut self) -> String {
        let (value, rest) = self.rest.split_once(';').unwrap_or((self.rest, ""));
        self.rest = rest;
        value.to_owned()
    }

    fn scaled(&mut self, own: f64) -> f64 {
        let value = self.value();
        let (number, times) = value
            .strip_suffix(['x', 'X'])
            .map_or((value.as_str(), false), |number| (number, true));
        match number.trim().parse::<f64>() {
            Ok(number) if number.is_finite() && number > 0.0 => {
                let next = if times { own * number } else { number };
                if next.is_finite() && next > 0.0 {
                    next
                } else {
                    own
                }
            }
            _ => own,
        }
    }

    fn side(&mut self) {
        let value = self.value();
        let Some((_, after)) = value.split_once('q') else {
            return;
        };
        self.out.push(Piece::Side(match after.chars().next() {
            Some('l' | 'j' | 'd') => Some(Side::Left),
            Some('c') => Some(Side::Middle),
            Some('r') => Some(Side::Right),
            _ => None,
        }));
    }

    fn code(&mut self, code: char) {
        match code {
            'P' | 'N' | 'X' => {
                self.push();
                self.out.push(Piece::Break);
            }
            '~' => self.run.push('\u{a0}'),
            '\\' | '{' | '}' => self.run.push(code),
            'U' => {
                let after = self.rest.strip_prefix('+');
                let found = after.and_then(|after| {
                    coded(after).map(|(letter, long)| (letter, after.get(long..)))
                });
                if let Some((letter, rest)) = found {
                    self.run.push(letter);
                    self.rest = rest.unwrap_or_default();
                }
            }
            _ => {
                self.push();
                match code {
                    'L' => self.style.under = true,
                    'l' => self.style.under = false,
                    'O' => self.style.over = true,
                    'o' => self.style.over = false,
                    'H' => self.style.height = self.scaled(self.style.height),
                    'W' => self.style.wide = self.scaled(self.style.wide),
                    'Q' => {
                        let lean = self.value().trim().parse::<f64>().unwrap_or(0.0);
                        self.style.lean = lean.to_radians();
                    }
                    'f' | 'F' => {
                        let value = self.value();
                        self.style.face = face(value.split('|').next().unwrap_or_default());
                    }
                    'S' => {
                        let body = self.value();
                        self.out.push(stack(&body, self.style));
                    }
                    'p' => self.side(),
                    'A' | 'C' | 'c' | 'T' | 't' => {
                        self.value();
                    }
                    _ => {}
                }
            }
        }
    }
}

pub(super) fn block(text: &str, style: Style) -> Vec<Piece> {
    let mut reader = Reader {
        rest: text,
        style,
        kept: Vec::new(),
        run: String::new(),
        out: Vec::new(),
    };
    while let Some(letter) = reader.rest.chars().next() {
        reader.rest = reader.rest.get(letter.len_utf8()..).unwrap_or_default();
        match letter {
            '\\' => {
                let code = reader.rest.chars().next().unwrap_or('\\');
                reader.rest = reader.rest.get(code.len_utf8()..).unwrap_or_default();
                reader.code(code);
            }
            '{' => {
                reader.push();
                reader.kept.push(reader.style);
            }
            '}' => {
                reader.push();
                reader.style = reader.kept.pop().unwrap_or(reader.style);
            }
            '^' => {
                let code = reader.rest.chars().next().unwrap_or(' ');
                reader.rest = reader.rest.get(code.len_utf8()..).unwrap_or_default();
                match code {
                    'J' => {
                        reader.push();
                        reader.out.push(Piece::Break);
                    }
                    'I' => reader.run.push_str("    "),
                    'M' => {}
                    ' ' => reader.run.push('^'),
                    code => reader.run.push(code),
                }
            }
            '\n' => {
                reader.push();
                reader.out.push(Piece::Break);
            }
            '\t' => reader.run.push_str("    "),
            letter => reader.run.push(letter),
        }
    }
    reader.push();
    reader.out
}

#[cfg(test)]
#[path = "code.test.rs"]
mod tests;
