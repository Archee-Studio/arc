use crate::ast::{Expr, ExprKind, Field, File, Input, Member, Part};
use crate::lexer::Span;
use crate::parse::parse;
use crate::report::Source;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use thiserror::Error;

const HEX_LOWER: &[u8; 16] = b"0123456789abcdef";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GdtKind {
    Straightness,
    Flatness,
    Circularity,
    Cylindricity,
    ProfileLine,
    ProfileSurface,
    Parallelism,
    Perpendicularity,
    Angularity,
    Position,
    Concentricity,
    Symmetry,
    CircularRunout,
    TotalRunout,
}

impl GdtKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Straightness => "straightness",
            Self::Flatness => "flatness",
            Self::Circularity => "circularity",
            Self::Cylindricity => "cylindricity",
            Self::ProfileLine => "profile_line",
            Self::ProfileSurface => "profile_surface",
            Self::Parallelism => "parallelism",
            Self::Perpendicularity => "perpendicularity",
            Self::Angularity => "angularity",
            Self::Position => "position",
            Self::Concentricity => "concentricity",
            Self::Symmetry => "symmetry",
            Self::CircularRunout => "circular_runout",
            Self::TotalRunout => "total_runout",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MaterialModifier {
    Mmc,
    Lmc,
    Rfs,
}

impl MaterialModifier {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Mmc => "mmc",
            Self::Lmc => "lmc",
            Self::Rfs => "rfs",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GdtFrame {
    pub characteristic: GdtKind,
    pub tolerance: f64,
    #[serde(default)]
    pub diameter_zone: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modifier: Option<MaterialModifier>,
    #[serde(default)]
    pub datums: Vec<String>,
}

impl GdtFrame {
    #[must_use]
    pub fn format_spec(&self) -> String {
        let mut out = String::with_capacity(48);
        out.push_str(self.characteristic.as_str());
        out.push(' ');
        if self.diameter_zone {
            out.push('Ø');
        }
        push_num(&mut out, self.tolerance);
        match self.modifier {
            Some(MaterialModifier::Mmc) => out.push_str(" M"),
            Some(MaterialModifier::Lmc) => out.push_str(" L"),
            Some(MaterialModifier::Rfs) | None => {}
        }
        for datum in &self.datums {
            let clean = datum.trim();
            if !clean.is_empty() {
                out.push_str(" | ");
                out.push_str(clean);
            }
        }
        out
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum PatchOp {
    SetNumber {
        path: String,
        value: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        unit: Option<String>,
    },
    SetText {
        path: String,
        value: String,
    },
    SetTolerance {
        path: String,
        fit: String,
    },
    AddGdt {
        target: String,
        frame: GdtFrame,
    },
    UpdateBomRow {
        part: String,
        qty: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        material: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sku: Option<String>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpanEdit {
    pub start: usize,
    pub end: usize,
    pub shifted_start: usize,
    pub shifted_end: usize,
    pub replacement: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PatchedSource {
    pub text: String,
    pub edits: Vec<SpanEdit>,
    pub changed: bool,
    pub revision_hash: String,
}

#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum PatchError {
    #[error("source failed to parse: {0}")]
    ParseFailed(String),
    #[error("patch path not found: {0}")]
    PathNotFound(String),
    #[error("target at `{0}` is not a numeric literal")]
    NotNumber(String),
    #[error("target at `{0}` is not a text literal")]
    NotText(String),
    #[error("invalid ISO fit specification: `{0}`")]
    InvalidFit(String),
    #[error("numeric value must be finite")]
    InvalidNumber,
    #[error("patch spans overlap at byte {0}")]
    OverlappingSpans(usize),
    #[error("patched source failed to re-parse: {0}")]
    ReparseFailed(String),
    #[error("target part `{0}` has no closing brace")]
    MissingPartBrace(String),
    #[error("text value contains unsupported control character")]
    InvalidText,
}

#[must_use]
pub fn revision_hash(text: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in text.as_bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    let mut buf = [0_u8; 16];
    for slot in buf.iter_mut().rev() {
        *slot = HEX_LOWER
            .get(usize::try_from(h & 0x0f).unwrap_or(0))
            .copied()
            .unwrap_or(b'0');
        h >>= 4;
    }
    std::str::from_utf8(&buf).unwrap_or("").to_owned()
}

fn push_u64(out: &mut String, mut v: u64) {
    let mut buf = [0_u8; 20];
    let mut p = 20_usize;
    while p > 0 {
        p -= 1;
        if let Some(s) = buf.get_mut(p) {
            *s = b'0' + u8::try_from(v % 10).unwrap_or(0);
        }
        v /= 10;
        if v == 0 {
            break;
        }
    }
    if let Some(s) = buf.get(p..).and_then(|b| std::str::from_utf8(b).ok()) {
        out.push_str(s);
    }
}

fn push_num(out: &mut String, v: f64) {
    let bits = v.to_bits();
    if bits & 0x7fff_ffff_ffff_ffff == 0 {
        out.push('0');
        return;
    }
    let exp = (bits >> 52) & 0x7ff;
    if (1023..=1072).contains(&exp) && v.abs() < 1e15 {
        let mant = (bits & ((1_u64 << 52) - 1)) | (1_u64 << 52);
        let frac = 52 - (exp - 1023);
        if frac == 0 || (mant & ((1_u64 << frac) - 1)) == 0 {
            if (bits >> 63) != 0 {
                out.push('-');
            }
            push_u64(out, mant >> frac);
            return;
        }
    }
    let s = format!("{v:.6}");
    out.push_str(s.trim_end_matches('0').trim_end_matches('.'));
}

#[must_use]
pub fn format_number(value: f64) -> String {
    let mut out = String::with_capacity(16);
    push_num(&mut out, value);
    out
}

#[must_use]
pub fn valid_fit(fit: &str) -> bool {
    let trimmed = fit.trim();
    if trimmed.is_empty() {
        return false;
    }
    let mut parts = trimmed.split('/');
    let Some(first) = parts.next() else {
        return false;
    };
    valid_single_fit(first)
        && match (parts.next(), parts.next()) {
            (None, None) => true,
            (Some(second), None) => valid_single_fit(second),
            _ => false,
        }
}

fn valid_single_fit(token: &str) -> bool {
    let bytes = token.as_bytes();
    let mut split = 0_usize;
    while bytes.get(split).is_some_and(u8::is_ascii_alphabetic) {
        split += 1;
    }
    if !(1..=2).contains(&split) || split == bytes.len() || bytes.len() - split > 2 {
        return false;
    }
    let mut grade = 0_u16;
    for &b in bytes.get(split..).unwrap_or(&[]) {
        if !b.is_ascii_digit() {
            return false;
        }
        grade = grade * 10 + u16::from(b - b'0');
    }
    grade <= 18
}

fn push_esc(out: &mut String, raw: &str) -> Result<(), PatchError> {
    if raw.bytes().any(|b| matches!(b, b'\n' | b'\r' | b'\0')) {
        return Err(PatchError::InvalidText);
    }
    if raw.as_bytes().contains(&b'"') {
        for ch in raw.chars() {
            out.push(if ch == '"' { '\'' } else { ch });
        }
    } else {
        out.push_str(raw);
    }
    Ok(())
}

fn quote_esc(raw: &str) -> Result<String, PatchError> {
    let mut out = String::with_capacity(raw.len() + 2);
    out.push('"');
    push_esc(&mut out, raw)?;
    out.push('"');
    Ok(out)
}

struct Ctx<'a> {
    file: &'a File,
    parts: Option<HashMap<&'a str, usize>>,
    braces: HashMap<usize, Option<usize>>,
}

impl<'a> Ctx<'a> {
    fn new(file: &'a File, ops_len: usize) -> Self {
        let parts = (file.parts.len() > 8 && ops_len > 1).then(|| {
            file.parts
                .iter()
                .enumerate()
                .map(|(i, p)| (p.name.text.as_str(), i))
                .collect()
        });
        Self {
            file,
            parts,
            braces: HashMap::new(),
        }
    }

    fn part(&self, name: &str) -> Option<(usize, &'a Part)> {
        let i = match &self.parts {
            Some(m) => *m.get(name)?,
            None => self.file.parts.iter().position(|p| p.name.text == name)?,
        };
        self.file.parts.get(i).map(|p| (i, p))
    }

    fn expr(&self, path: &str) -> Option<&'a Expr> {
        let mut it = path.split('.').filter(|s| !s.is_empty());
        let first = it.next()?;
        let (part, seg0) = match self.part(first) {
            Some((_, p)) => (p, it.next()?),
            None if self.file.parts.len() == 1 => (self.file.parts.first()?, first),
            None => return None,
        };
        let mut cur = member_expr(part.member(seg0)?)?;
        for seg in it {
            match &cur.kind {
                ExprKind::Record { fields, .. } => {
                    cur = &fields.iter().find(|f| f.name.text == seg)?.value;
                }
                _ => return None,
            }
        }
        Some(cur)
    }

    fn insert_end(
        &mut self,
        text: &str,
        idx: usize,
        part: &Part,
        line: &str,
    ) -> Result<(usize, usize, String), PatchError> {
        let brace = match self.braces.get(&idx) {
            Some(&b) => b,
            None => {
                let b = part_closing_brace(text, part);
                self.braces.insert(idx, b);
                b
            }
        }
        .ok_or_else(|| PatchError::MissingPartBrace(part.name.text.clone()))?;
        let mut s = String::with_capacity(line.len() + 4);
        if brace > 0 && !text.get(..brace).unwrap_or("").ends_with('\n') {
            s.push('\n');
        }
        s.push_str("  ");
        s.push_str(line);
        s.push('\n');
        Ok((brace, brace, s))
    }
}

fn member_expr(m: &Member) -> Option<&Expr> {
    match m {
        Member::In(Input { value, .. }) => value.as_ref(),
        Member::Let(Field { value, .. })
        | Member::Seal(Field { value, .. })
        | Member::Set(Field { value, .. }) => Some(value),
        _ => None,
    }
}

fn num_parts(expr: &Expr) -> Option<(Span, f64, Option<&str>, Option<&str>)> {
    let e = match &expr.kind {
        ExprKind::Negate(inner) => inner.as_ref(),
        _ => expr,
    };
    match &e.kind {
        ExprKind::Number { value, unit, fit } => {
            let neg = matches!(expr.kind, ExprKind::Negate(_));
            let u = unit.as_ref().map(|u| u.name.as_str());
            Some((
                expr.span,
                if neg { -*value } else { *value },
                u,
                fit.as_deref(),
            ))
        }
        _ => None,
    }
}

fn part_closing_brace(text: &str, part: &Part) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut pos = part.name.span.end;
    let mut depth = 0_usize;
    let mut in_string = false;
    let mut in_raw_string = false;
    let mut in_comment = false;
    while let Some(&byte) = bytes.get(pos) {
        if in_comment {
            if byte == b'\n' {
                in_comment = false;
            }
            pos += 1;
            continue;
        }
        if in_raw_string {
            if byte == b'"'
                && bytes.get(pos + 1) == Some(&b'"')
                && bytes.get(pos + 2) == Some(&b'"')
            {
                in_raw_string = false;
                pos += 3;
                continue;
            }
            pos += 1;
            continue;
        }
        if in_string {
            if byte == b'"' {
                in_string = false;
            }
            pos += 1;
            continue;
        }
        if byte == b'/' && bytes.get(pos + 1) == Some(&b'/') {
            in_comment = true;
            pos += 2;
            continue;
        }
        if byte == b'"' && bytes.get(pos + 1) == Some(&b'"') && bytes.get(pos + 2) == Some(&b'"') {
            in_raw_string = true;
            pos += 3;
            continue;
        }
        match byte {
            b'"' => in_string = true,
            b'{' => depth += 1,
            b'}' if depth == 1 => return Some(pos),
            b'}' => depth = depth.saturating_sub(1),
            _ => {}
        }
        pos += 1;
    }
    None
}

fn fmt_num_edit(val: f64, u: Option<&str>, f: Option<&str>) -> String {
    let mut r = String::with_capacity(24);
    push_num(&mut r, val);
    if let Some(u) = u.filter(|x| !x.is_empty()) {
        r.push(' ');
        r.push_str(u);
        if let Some(f) = f.filter(|x| !x.is_empty()) {
            r.push(' ');
            r.push_str(f);
        }
    }
    r
}

fn plan_raw_edit(
    src: &str,
    ctx: &mut Ctx<'_>,
    op: &PatchOp,
    out: &mut Vec<(usize, usize, String)>,
) -> Result<(), PatchError> {
    let nf = |p: &String| PatchError::PathNotFound(p.clone());
    let nn = |p: &String| PatchError::NotNumber(p.clone());
    match op {
        PatchOp::SetNumber { path, value, unit } => {
            if !value.is_finite() {
                return Err(PatchError::InvalidNumber);
            }
            let e = ctx.expr(path).ok_or_else(|| nf(path))?;
            let (sp, _, eu, ef) = num_parts(e).ok_or_else(|| nn(path))?;
            out.push((
                sp.start,
                sp.end,
                fmt_num_edit(*value, unit.as_deref().or(eu), ef),
            ));
        }
        PatchOp::SetText { path, value } => {
            let q = quote_esc(value)?;
            let e = ctx.expr(path).ok_or_else(|| nf(path))?;
            if !matches!(e.kind, ExprKind::Text(_)) {
                return Err(PatchError::NotText(path.clone()));
            }
            out.push((e.span.start, e.span.end, q));
        }
        PatchOp::SetTolerance { path, fit } => {
            let t = fit.trim();
            if !valid_fit(t) {
                return Err(PatchError::InvalidFit(fit.clone()));
            }
            let e = ctx.expr(path).ok_or_else(|| nf(path))?;
            let (sp, num, eu, _) = num_parts(e).ok_or_else(|| nn(path))?;
            out.push((
                sp.start,
                sp.end,
                fmt_num_edit(num, Some(eu.unwrap_or("mm")), Some(t)),
            ));
        }
        PatchOp::AddGdt { target, frame } => {
            if !frame.tolerance.is_finite() || frame.tolerance <= 0.0 {
                return Err(PatchError::InvalidNumber);
            }
            let (i, p) = ctx
                .part(target)
                .or_else(|| target.split('.').next().and_then(|n| ctx.part(n)))
                .ok_or_else(|| nf(target))?;
            let spec = frame.format_spec();
            if let Some(ex) = p.member("gdt").and_then(member_expr)
                && matches!(ex.kind, ExprKind::Text(_))
            {
                out.push((ex.span.start, ex.span.end, quote_esc(&spec)?));
                return Ok(());
            }
            let mut ln = String::with_capacity(spec.len() + 14);
            ln.push_str("let gdt = \"");
            push_esc(&mut ln, &spec)?;
            ln.push('"');
            out.push(ctx.insert_end(src, i, p, &ln)?);
        }
        PatchOp::UpdateBomRow {
            part: n,
            qty,
            material,
            sku,
        } => {
            let (i, p) = ctx.part(n).ok_or_else(|| nf(n))?;
            let mut ex = String::new();
            let kv = |b: &mut String, k: &str| {
                if !b.is_empty() {
                    b.push_str("\n  ");
                }
                b.push_str("let ");
                b.push_str(k);
                b.push_str(" = ");
            };
            if let Some(nd) = p.member("qty").and_then(member_expr) {
                let mut v = String::with_capacity(10);
                push_u64(&mut v, u64::from(*qty));
                out.push((nd.span.start, nd.span.end, v));
            } else {
                kv(&mut ex, "qty");
                push_u64(&mut ex, u64::from(*qty));
            }
            for (k, val) in [("material", material), ("sku", sku)] {
                if let Some(raw) = val {
                    if let Some(nd) = p.member(k).and_then(member_expr) {
                        out.push((nd.span.start, nd.span.end, quote_esc(raw)?));
                    } else {
                        kv(&mut ex, k);
                        ex.push('"');
                        push_esc(&mut ex, raw)?;
                        ex.push('"');
                    }
                }
            }
            if !ex.is_empty() {
                out.push(ctx.insert_end(src, i, p, &ex)?);
            }
        }
    }
    Ok(())
}

fn splice_edits(
    src: &str,
    mut raw: Vec<(usize, usize, String)>,
) -> Result<(String, Vec<SpanEdit>), PatchError> {
    raw.retain(|(s, e, r)| src.get(*s..*e).unwrap_or("") != r.as_str());
    raw.sort_by_key(|(s, e, _)| (*s, *e));
    let mut merged: Vec<(usize, usize, String)> = Vec::with_capacity(raw.len());
    for (s, e, r) in raw {
        if let Some((ps, pe, pr)) = merged.last_mut() {
            if *ps == s && *pe == e {
                if s == e {
                    pr.push_str(&r);
                } else {
                    *pr = r;
                }
                continue;
            }
            if *pe > s {
                return Err(PatchError::OverlappingSpans(s));
            }
        }
        merged.push((s, e, r));
    }
    if merged.is_empty() {
        return Ok((src.to_owned(), Vec::new()));
    }
    let out_len = merged.iter().fold(src.len(), |acc, (s, e, r)| {
        acc.saturating_sub(e.saturating_sub(*s))
            .saturating_add(r.len())
    });
    let mut out = String::with_capacity(out_len);
    let mut cur = 0_usize;
    let mut shift: isize = 0;
    let mut edits = Vec::with_capacity(merged.len());
    for (s, e, r) in merged {
        out.push_str(src.get(cur..s).unwrap_or(""));
        let ss = usize::try_from(isize::try_from(s).unwrap_or(0) + shift).unwrap_or(out.len());
        out.push_str(&r);
        let se = ss + r.len();
        shift += isize::try_from(r.len()).unwrap_or(0) - isize::try_from(e - s).unwrap_or(0);
        cur = e;
        edits.push(SpanEdit {
            start: s,
            end: e,
            shifted_start: ss,
            shifted_end: se,
            replacement: r,
        });
    }
    out.push_str(src.get(cur..).unwrap_or(""));
    Ok((out, edits))
}

fn join_reports(reports: &[crate::report::Report]) -> String {
    reports
        .iter()
        .map(|r| r.message.as_str())
        .collect::<Vec<_>>()
        .join("; ")
}

pub fn apply_patches(source: &Source, ops: &[PatchOp]) -> Result<PatchedSource, PatchError> {
    let (file, reports) = parse(source);
    if !reports.is_empty() {
        return Err(PatchError::ParseFailed(join_reports(&reports)));
    }
    let mut ctx = Ctx::new(&file, ops.len());
    let mut raw: Vec<(usize, usize, String)> = Vec::with_capacity(ops.len());
    for op in ops {
        plan_raw_edit(&source.text, &mut ctx, op, &mut raw)?;
    }
    let (out, edits) = splice_edits(&source.text, raw)?;
    if edits.is_empty() {
        return Ok(PatchedSource {
            text: out,
            edits,
            changed: false,
            revision_hash: revision_hash(&source.text),
        });
    }
    let reparsed = Source::new(source.name.as_str(), out.as_str());
    let (_, after_reports) = parse(&reparsed);
    if !after_reports.is_empty() {
        return Err(PatchError::ReparseFailed(join_reports(&after_reports)));
    }
    let hash = revision_hash(&out);
    Ok(PatchedSource {
        text: out,
        edits,
        changed: true,
        revision_hash: hash,
    })
}

#[cfg(test)]
#[path = "patch.test.rs"]
mod tests;
