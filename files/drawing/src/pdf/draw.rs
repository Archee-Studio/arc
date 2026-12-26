use std::collections::BTreeMap;

use arc_cad::P2;

use super::cmap::CMap;
use super::curve::{Seg, TINY, classify_dash, convert_segs};
use super::syntax::{Cursor, decode_text};
use super::text::{
    RawStroke, classify_strokes, cmyk_to_rgb, coalesce_words, detect_scale, is_high_chroma,
};
use crate::ink::{Drawing, Word};

const MAX_FORM_DEPTH: usize = 8;

#[derive(Clone, Copy, Debug)]
pub(super) struct Mat {
    a: f64,
    b: f64,
    c: f64,
    d: f64,
    e: f64,
    f: f64,
}

impl Mat {
    pub(super) const fn identity() -> Self {
        Self {
            a: 1.0,
            b: 0.0,
            c: 0.0,
            d: 1.0,
            e: 0.0,
            f: 0.0,
        }
    }

    pub(super) const fn new(a: f64, b: f64, c: f64, d: f64, e: f64, f: f64) -> Self {
        Self { a, b, c, d, e, f }
    }

    fn concat(self, outer: Self) -> Self {
        Self {
            a: self.a.mul_add(outer.a, self.b * outer.c),
            b: self.a.mul_add(outer.b, self.b * outer.d),
            c: self.c.mul_add(outer.a, self.d * outer.c),
            d: self.c.mul_add(outer.b, self.d * outer.d),
            e: self.e.mul_add(outer.a, self.f.mul_add(outer.c, outer.e)),
            f: self.e.mul_add(outer.b, self.f.mul_add(outer.d, outer.f)),
        }
    }

    fn apply(self, x: f64, y: f64) -> P2 {
        P2::new(
            self.a.mul_add(x, self.c.mul_add(y, self.e)),
            self.b.mul_add(x, self.d.mul_add(y, self.f)),
        )
    }

    fn scale(self) -> f64 {
        let det = self.a.mul_add(self.d, -(self.b * self.c)).abs();
        det.sqrt()
    }
}

#[derive(Clone, Debug)]
struct State {
    ctm: Mat,
    width: f64,
    dash: Vec<f64>,
    font_name: String,
    font_size: f64,
    leading: f64,
    stroke_rgb: [f64; 3],
}

impl Default for State {
    fn default() -> Self {
        Self {
            ctm: Mat::identity(),
            width: 1.0,
            dash: Vec::new(),
            font_name: String::new(),
            font_size: 12.0,
            leading: 0.0,
            stroke_rgb: [0.0, 0.0, 0.0],
        }
    }
}

#[derive(Clone, Debug)]
enum Val {
    Num(f64),
    Name(String),
    Str(Vec<u8>),
    Array(Vec<Self>),
}

impl Val {
    fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Num(value) => value.is_finite().then_some(*value),
            _ => None,
        }
    }

    fn as_name(&self) -> Option<&str> {
        match self {
            Self::Name(name) => Some(name.as_str()),
            _ => None,
        }
    }

    fn as_bytes(&self) -> Option<&[u8]> {
        match self {
            Self::Str(bytes) => Some(bytes.as_slice()),
            _ => None,
        }
    }

    fn as_array(&self) -> Option<&[Self]> {
        match self {
            Self::Array(items) => Some(items.as_slice()),
            _ => None,
        }
    }
}

fn read_array_val(cursor: &mut Cursor<'_>, depth: usize) -> Option<Vec<Val>> {
    let mut items = Vec::new();
    loop {
        cursor.skip_ws();
        if cursor.peek()? == b']' {
            cursor.pos += 1;
            return Some(items);
        }
        items.push(read_val(cursor, depth + 1)?);
    }
}

fn read_val(cursor: &mut Cursor<'_>, depth: usize) -> Option<Val> {
    if depth > 16 {
        return None;
    }
    cursor.skip_ws();
    match cursor.peek()? {
        b'/' => cursor.read_name().map(Val::Name),
        b'(' => cursor.read_literal_str().map(Val::Str),
        b'<' if cursor.starts_with(b"<<") => None,
        b'<' => cursor.read_hex_str().map(Val::Str),
        b'[' => {
            cursor.pos += 1;
            read_array_val(cursor, depth + 1).map(Val::Array)
        }
        _ => {
            let word = cursor.read_word()?;
            let text = std::str::from_utf8(word).ok()?;
            text.parse::<f64>().ok().map(Val::Num)
        }
    }
}

fn skip_dict(cursor: &mut Cursor<'_>) {
    if !cursor.starts_with(b"<<") {
        return;
    }
    cursor.pos += 2;
    let mut depth: usize = 1;
    while cursor.peek().is_some() && depth > 0 {
        cursor.skip_ws();
        if cursor.starts_with(b"<<") {
            depth += 1;
            cursor.pos += 2;
        } else if cursor.starts_with(b">>") {
            depth -= 1;
            cursor.pos += 2;
        } else if cursor.peek() == Some(b'(') {
            let _skipped = cursor.read_literal_str();
        } else if cursor.peek() == Some(b'<') {
            let _skipped = cursor.read_hex_str();
        } else if cursor.peek() == Some(b'/') {
            let _skipped = cursor.read_name();
        } else {
            cursor.pos += 1;
        }
    }
}

fn last_n_nums(args: &[Val], count: usize) -> Option<Vec<f64>> {
    let start = args.len().checked_sub(count)?;
    args.get(start..)?
        .iter()
        .map(Val::as_f64)
        .collect::<Option<Vec<f64>>>()
}

pub(super) struct FormData {
    pub(super) data: Vec<u8>,
    pub(super) matrix: Mat,
    pub(super) forms: BTreeMap<String, FormData>,
    pub(super) cmaps: BTreeMap<String, CMap>,
}

pub(super) struct Runner<'f> {
    stack: Vec<State>,
    state: State,
    segs: Vec<Seg>,
    current: Option<P2>,
    start: Option<P2>,
    text_mat: Mat,
    line_mat: Mat,
    raw_strokes: Vec<RawStroke>,
    words: Vec<Word>,
    forms: &'f BTreeMap<String, FormData>,
    cmaps: &'f BTreeMap<String, CMap>,
}

impl<'f> Runner<'f> {
    pub(super) fn new(
        base: Mat,
        forms: &'f BTreeMap<String, FormData>,
        cmaps: &'f BTreeMap<String, CMap>,
    ) -> Self {
        Self {
            stack: Vec::new(),
            state: State {
                ctm: base,
                ..State::default()
            },
            segs: Vec::new(),
            current: None,
            start: None,
            text_mat: Mat::identity(),
            line_mat: Mat::identity(),
            raw_strokes: Vec::new(),
            words: Vec::new(),
            forms,
            cmaps,
        }
    }

    fn flush_stroke(&mut self) {
        if !is_high_chroma(self.state.stroke_rgb) {
            let paths = convert_segs(&self.segs);
            let width_mm = self.state.width * self.state.ctm.scale();
            let dash = classify_dash(&self.state.dash);
            for path in paths {
                self.raw_strokes.push(RawStroke {
                    path,
                    width_mm,
                    dash,
                });
            }
        }
        self.clear_path();
    }

    fn decode_str(&self, bytes: &[u8]) -> String {
        if let Some(cmap) = self.cmaps.get(&self.state.font_name) {
            cmap.decode(bytes)
        } else {
            decode_text(bytes)
        }
    }

    fn clear_path(&mut self) {
        self.segs.clear();
        self.current = None;
        self.start = None;
    }

    fn close_subpath(&mut self) {
        if let (Some(curr), Some(begin)) = (self.current, self.start) {
            if curr.to(begin) > TINY {
                self.segs.push(Seg::Line(curr, begin));
            }
            self.current = Some(begin);
        }
    }

    fn emit_word(&mut self, text: String) {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return;
        }
        let combined = self.text_mat.concat(self.state.ctm);
        let at = combined.apply(0.0, 0.0);
        let height = (self.state.font_size * combined.scale()).max(0.5);
        self.words.push(Word {
            text: trimmed.to_owned(),
            at,
            height,
            paper: true,
        });
    }

    fn line_feed(&mut self) {
        let shift = Mat::new(1.0, 0.0, 0.0, 1.0, 0.0, -self.state.leading);
        self.line_mat = shift.concat(self.line_mat);
        self.text_mat = self.line_mat;
    }

    fn handle_path_op(&mut self, op: &[u8], args: &[Val]) -> bool {
        match op {
            b"m" => {
                if let Some(nums) = last_n_nums(args, 2)
                    && let [x, y] = *nums.as_slice()
                {
                    let p = self.state.ctm.apply(x, y);
                    self.current = Some(p);
                    self.start = Some(p);
                }
            }
            b"l" => {
                if let (Some(curr), Some(nums)) = (self.current, last_n_nums(args, 2))
                    && let [x, y] = *nums.as_slice()
                {
                    let p = self.state.ctm.apply(x, y);
                    self.segs.push(Seg::Line(curr, p));
                    self.current = Some(p);
                }
            }
            b"c" => {
                if let (Some(p0), Some(nums)) = (self.current, last_n_nums(args, 6))
                    && let [x1, y1, x2, y2, x3, y3] = *nums.as_slice()
                {
                    let p1 = self.state.ctm.apply(x1, y1);
                    let p2 = self.state.ctm.apply(x2, y2);
                    let p3 = self.state.ctm.apply(x3, y3);
                    self.segs.push(Seg::Cubic(p0, p1, p2, p3));
                    self.current = Some(p3);
                }
            }
            b"v" => {
                if let (Some(p0), Some(nums)) = (self.current, last_n_nums(args, 4))
                    && let [x2, y2, x3, y3] = *nums.as_slice()
                {
                    let p2 = self.state.ctm.apply(x2, y2);
                    let p3 = self.state.ctm.apply(x3, y3);
                    self.segs.push(Seg::Cubic(p0, p0, p2, p3));
                    self.current = Some(p3);
                }
            }
            b"y" => {
                if let (Some(p0), Some(nums)) = (self.current, last_n_nums(args, 4))
                    && let [x1, y1, x3, y3] = *nums.as_slice()
                {
                    let p1 = self.state.ctm.apply(x1, y1);
                    let p3 = self.state.ctm.apply(x3, y3);
                    self.segs.push(Seg::Cubic(p0, p1, p3, p3));
                    self.current = Some(p3);
                }
            }
            b"re" => {
                if let Some(nums) = last_n_nums(args, 4)
                    && let [x, y, w, h] = *nums.as_slice()
                {
                    let a = self.state.ctm.apply(x, y);
                    let b = self.state.ctm.apply(x + w, y);
                    let c = self.state.ctm.apply(x + w, y + h);
                    let d = self.state.ctm.apply(x, y + h);
                    self.segs.push(Seg::Line(a, b));
                    self.segs.push(Seg::Line(b, c));
                    self.segs.push(Seg::Line(c, d));
                    self.segs.push(Seg::Line(d, a));
                    self.current = Some(a);
                    self.start = Some(a);
                }
            }
            b"h" => self.close_subpath(),
            b"S" | b"B" | b"B*" => self.flush_stroke(),
            b"s" | b"b" | b"b*" => {
                self.close_subpath();
                self.flush_stroke();
            }
            b"f" | b"F" | b"f*" | b"n" => self.clear_path(),
            _ => return false,
        }
        true
    }

    fn handle_text_op(&mut self, op: &[u8], args: &[Val]) -> bool {
        match op {
            b"BT" => {
                self.text_mat = Mat::identity();
                self.line_mat = Mat::identity();
            }
            b"ET" => {}
            b"Tf" => {
                if let Some(name) = args.iter().rev().find_map(Val::as_name) {
                    name.clone_into(&mut self.state.font_name);
                }
                if let Some(size) = args.last().and_then(Val::as_f64) {
                    self.state.font_size = size.abs();
                }
            }
            b"TL" => {
                if let Some(lead) = args.last().and_then(Val::as_f64) {
                    self.state.leading = lead;
                }
            }
            b"Tm" => {
                if let Some(nums) = last_n_nums(args, 6)
                    && let [a, b, c, d, e, f] = *nums.as_slice()
                {
                    let mat = Mat::new(a, b, c, d, e, f);
                    self.text_mat = mat;
                    self.line_mat = mat;
                }
            }
            b"Td" => {
                if let Some(nums) = last_n_nums(args, 2)
                    && let [tx, ty] = *nums.as_slice()
                {
                    self.line_mat = Mat::new(1.0, 0.0, 0.0, 1.0, tx, ty).concat(self.line_mat);
                    self.text_mat = self.line_mat;
                }
            }
            b"TD" => {
                if let Some(nums) = last_n_nums(args, 2)
                    && let [tx, ty] = *nums.as_slice()
                {
                    self.state.leading = -ty;
                    self.line_mat = Mat::new(1.0, 0.0, 0.0, 1.0, tx, ty).concat(self.line_mat);
                    self.text_mat = self.line_mat;
                }
            }
            b"T*" => self.line_feed(),
            b"Tj" => {
                if let Some(bytes) = args.last().and_then(Val::as_bytes) {
                    self.emit_word(self.decode_str(bytes));
                }
            }
            b"'" | b"\"" => {
                self.line_feed();
                if let Some(bytes) = args.last().and_then(Val::as_bytes) {
                    self.emit_word(self.decode_str(bytes));
                }
            }
            b"TJ" => {
                if let Some(items) = args.last().and_then(Val::as_array) {
                    let mut combined = String::new();
                    for item in items {
                        match item {
                            Val::Str(bytes) => combined.push_str(&self.decode_str(bytes)),
                            Val::Num(kern) if *kern < -120.0 && !combined.ends_with(' ') => {
                                combined.push(' ');
                            }
                            _ => {}
                        }
                    }
                    self.emit_word(combined);
                }
            }
            _ => return false,
        }
        true
    }

    fn handle_state_op(&mut self, op: &[u8], args: &[Val], depth: usize) {
        match op {
            b"q" => self.stack.push(self.state.clone()),
            b"Q" => {
                if let Some(saved) = self.stack.pop() {
                    self.state = saved;
                }
            }
            b"cm" => {
                if let Some(nums) = last_n_nums(args, 6)
                    && let [a, b, c, d, e, f] = *nums.as_slice()
                {
                    self.state.ctm = Mat::new(a, b, c, d, e, f).concat(self.state.ctm);
                }
            }
            b"w" => {
                if let Some(width) = args.last().and_then(Val::as_f64) {
                    self.state.width = width.max(0.0);
                }
            }
            b"d" => {
                if let Some(arr) = args.iter().rev().find_map(Val::as_array) {
                    self.state.dash = arr.iter().filter_map(Val::as_f64).collect();
                }
            }
            b"G" => {
                if let Some(gray) = args.last().and_then(Val::as_f64) {
                    let g = gray.clamp(0.0, 1.0);
                    self.state.stroke_rgb = [g, g, g];
                }
            }
            b"RG" => {
                if let Some(nums) = last_n_nums(args, 3)
                    && let [r, g, b] = *nums.as_slice()
                {
                    self.state.stroke_rgb =
                        [r.clamp(0.0, 1.0), g.clamp(0.0, 1.0), b.clamp(0.0, 1.0)];
                }
            }
            b"K" => {
                if let Some(nums) = last_n_nums(args, 4)
                    && let [c, m, y, k] = *nums.as_slice()
                {
                    self.state.stroke_rgb = cmyk_to_rgb(c, m, y, k);
                }
            }
            b"g" | b"rg" | b"k" => {}
            b"Do" if depth < MAX_FORM_DEPTH => {
                if let Some(name) = args.last().and_then(Val::as_name)
                    && let Some(form) = self.forms.get(name)
                {
                    let saved = self.state.clone();
                    let saved_forms = self.forms;
                    let saved_cmaps = self.cmaps;
                    self.state.ctm = form.matrix.concat(self.state.ctm);
                    self.forms = &form.forms;
                    if !form.cmaps.is_empty() {
                        self.cmaps = &form.cmaps;
                    }
                    self.run(&form.data, depth + 1);
                    self.cmaps = saved_cmaps;
                    self.forms = saved_forms;
                    self.state = saved;
                }
            }
            _ => {}
        }
    }

    pub(super) fn run(&mut self, data: &[u8], depth: usize) {
        let mut cursor = Cursor::new(data, 0);
        let mut args: Vec<Val> = Vec::new();
        while let Some(byte) = {
            cursor.skip_ws();
            cursor.peek()
        } {
            if byte == b'<' && cursor.starts_with(b"<<") {
                skip_dict(&mut cursor);
                continue;
            }
            if matches!(byte, b'/' | b'(' | b'<' | b'[') {
                if let Some(val) = read_val(&mut cursor, 0) {
                    args.push(val);
                } else {
                    cursor.pos += 1;
                }
                continue;
            }
            if matches!(byte, b']' | b'}' | b'{' | b')' | b'>') {
                cursor.pos += 1;
                continue;
            }
            let Some(word) = cursor.read_word() else {
                cursor.pos += 1;
                continue;
            };
            if let Ok(text) = std::str::from_utf8(word)
                && let Ok(num) = text.parse::<f64>()
                && num.is_finite()
            {
                args.push(Val::Num(num));
                continue;
            }
            if !self.handle_path_op(word, &args) && !self.handle_text_op(word, &args) {
                self.handle_state_op(word, &args, depth);
            }
            args.clear();
        }
    }

    pub(super) fn finish(self) -> Drawing {
        let merged = coalesce_words(self.words);
        let scale = detect_scale(&merged).unwrap_or(1.0);
        let strokes = classify_strokes(self.raw_strokes, scale);
        let words = merged
            .into_iter()
            .map(|word| Word {
                text: word.text,
                at: P2::new(word.at.x * scale, word.at.y * scale),
                height: word.height * scale,
                paper: true,
            })
            .collect();
        Drawing {
            strokes,
            words,
            bare: false,
            ..Drawing::default()
        }
    }
}
