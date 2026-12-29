use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::ast::{Expr, ExprKind, Field, File, Input, Member, Part};
use crate::lexer::Span;
use crate::parse::parse;
use crate::report::Source;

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
        let zone = if self.diameter_zone { "Ø" } else { "" };
        let modifier = match self.modifier {
            Some(MaterialModifier::Mmc) => " M",
            Some(MaterialModifier::Lmc) => " L",
            Some(MaterialModifier::Rfs) | None => "",
        };
        let mut parts = vec![format!(
            "{} {zone}{}{modifier}",
            self.characteristic.as_str(),
            format_number(self.tolerance)
        )];
        for datum in &self.datums {
            let clean = datum.trim();
            if !clean.is_empty() {
                parts.push(clean.to_owned());
            }
        }
        parts.join(" | ")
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
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

#[must_use]
pub fn format_number(value: f64) -> String {
    if value == 0.0 {
        return "0".to_owned();
    }
    if value.fract() == 0.0 && value.abs() < 1e15 {
        return format!("{value:.0}");
    }
    let formatted = format!("{value:.6}");
    formatted
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_owned()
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
    if !valid_single_fit(first) {
        return false;
    }
    match (parts.next(), parts.next()) {
        (None, None) => true,
        (Some(second), None) => valid_single_fit(second),
        _ => false,
    }
}

fn valid_single_fit(token: &str) -> bool {
    let bytes = token.as_bytes();
    let mut split = 0_usize;
    while split < bytes.len() && bytes.get(split).is_some_and(u8::is_ascii_alphabetic) {
        split += 1;
    }
    if !(1..=2).contains(&split) || split == bytes.len() || bytes.len() - split > 2 {
        return false;
    }
    let mut grade = 0_u16;
    for &byte in bytes.get(split..).unwrap_or(&[]) {
        if !byte.is_ascii_digit() {
            return false;
        }
        grade = grade * 10 + u16::from(byte - b'0');
    }
    grade <= 18
}

fn escape_text(raw: &str) -> Result<String, PatchError> {
    if raw.chars().any(|ch| matches!(ch, '\n' | '\r' | '\0')) {
        return Err(PatchError::InvalidText);
    }
    Ok(raw.replace('"', "'"))
}

fn find_part<'a>(file: &'a File, name: &str) -> Option<&'a Part> {
    file.parts.iter().find(|part| part.name.text == name)
}

fn split_path<'a, 'p>(file: &'a File, path: &'p str) -> Option<(&'a Part, Vec<&'p str>)> {
    let segments: Vec<&str> = path.split('.').filter(|seg| !seg.is_empty()).collect();
    let (first, rest) = segments.split_first()?;
    if let Some(part) = find_part(file, first) {
        if rest.is_empty() {
            return None;
        }
        return Some((part, rest.to_vec()));
    }
    if file.parts.len() == 1 {
        return Some((file.parts.first()?, segments));
    }
    None
}

fn member_expr(member: &Member) -> Option<&Expr> {
    match member {
        Member::In(Input { value, .. }) => value.as_ref(),
        Member::Let(Field { value, .. })
        | Member::Seal(Field { value, .. })
        | Member::Set(Field { value, .. }) => Some(value),
        Member::Join(_) | Member::Check { .. } | Member::When { .. } => None,
    }
}

fn resolve_expr<'a>(file: &'a File, path: &str) -> Option<&'a Expr> {
    let (part, segments) = split_path(file, path)?;
    let (first, rest) = segments.split_first()?;
    let mut current = member_expr(part.member(first)?)?;
    for segment in rest {
        match &current.kind {
            ExprKind::Record { fields, .. } => {
                let field = fields.iter().find(|field| field.name.text == *segment)?;
                current = &field.value;
            }
            _ => return None,
        }
    }
    Some(current)
}

fn number_parts(expr: &Expr) -> Option<(Span, bool, Option<&str>, Option<&str>)> {
    match &expr.kind {
        ExprKind::Number { unit, fit, .. } => Some((
            expr.span,
            false,
            unit.as_ref().map(|u| u.name.as_str()),
            fit.as_deref(),
        )),
        ExprKind::Negate(inner) => match &inner.kind {
            ExprKind::Number { unit, fit, .. } => Some((
                expr.span,
                true,
                unit.as_ref().map(|u| u.name.as_str()),
                fit.as_deref(),
            )),
            _ => None,
        },
        _ => None,
    }
}

fn part_closing_brace(text: &str, part: &Part) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut pos = part.name.span.end;
    let mut depth = 0_usize;
    let mut in_string = false;
    let mut in_comment = false;
    while let Some(&byte) = bytes.get(pos) {
        if in_comment {
            if byte == b'\n' {
                in_comment = false;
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
        match byte {
            b'"' => in_string = true,
            b'{' => depth += 1,
            b'}' => {
                if depth == 1 {
                    return Some(pos);
                }
                depth = depth.saturating_sub(1);
            }
            _ => {}
        }
        pos += 1;
    }
    None
}

fn insert_before_brace(
    text: &str,
    part: &Part,
    line: &str,
) -> Result<(usize, usize, String), PatchError> {
    let brace = part_closing_brace(text, part)
        .ok_or_else(|| PatchError::MissingPartBrace(part.name.text.clone()))?;
    let prefix = text.get(..brace).unwrap_or("");
    let needs_newline = !prefix.is_empty() && !prefix.ends_with('\n');
    let insertion = if needs_newline {
        format!("\n  {line}\n")
    } else {
        format!("  {line}\n")
    };
    Ok((brace, brace, insertion))
}

fn plan_raw_edit(
    source: &Source,
    file: &File,
    op: &PatchOp,
) -> Result<Vec<(usize, usize, String)>, PatchError> {
    match op {
        PatchOp::SetNumber { path, value, unit } => {
            if !value.is_finite() {
                return Err(PatchError::InvalidNumber);
            }
            let expr =
                resolve_expr(file, path).ok_or_else(|| PatchError::PathNotFound(path.clone()))?;
            let (span, _, existing_unit, existing_fit) =
                number_parts(expr).ok_or_else(|| PatchError::NotNumber(path.clone()))?;
            let chosen_unit = unit.as_deref().or(existing_unit);
            let mut replacement = format_number(*value);
            if let Some(u) = chosen_unit.filter(|u| !u.is_empty()) {
                replacement.push(' ');
                replacement.push_str(u);
                if let Some(f) = existing_fit.filter(|f| !f.is_empty()) {
                    replacement.push(' ');
                    replacement.push_str(f);
                }
            }
            Ok(vec![(span.start, span.end, replacement)])
        }
        PatchOp::SetText { path, value } => {
            let clean = escape_text(value)?;
            let expr =
                resolve_expr(file, path).ok_or_else(|| PatchError::PathNotFound(path.clone()))?;
            if !matches!(expr.kind, ExprKind::Text(_)) {
                return Err(PatchError::NotText(path.clone()));
            }
            Ok(vec![(
                expr.span.start,
                expr.span.end,
                format!("\"{clean}\""),
            )])
        }
        PatchOp::SetTolerance { path, fit } => {
            let trimmed = fit.trim();
            if !valid_fit(trimmed) {
                return Err(PatchError::InvalidFit(fit.clone()));
            }
            let expr =
                resolve_expr(file, path).ok_or_else(|| PatchError::PathNotFound(path.clone()))?;
            let (span, _, existing_unit, _) =
                number_parts(expr).ok_or_else(|| PatchError::NotNumber(path.clone()))?;
            let num = match &expr.kind {
                ExprKind::Number { value, .. } => *value,
                ExprKind::Negate(inner) => match &inner.kind {
                    ExprKind::Number { value, .. } => -*value,
                    _ => return Err(PatchError::NotNumber(path.clone())),
                },
                _ => return Err(PatchError::NotNumber(path.clone())),
            };
            let u = existing_unit.unwrap_or("mm");
            let replacement = format!("{} {u} {trimmed}", format_number(num));
            Ok(vec![(span.start, span.end, replacement)])
        }
        PatchOp::AddGdt { target, frame } => {
            if !frame.tolerance.is_finite() || frame.tolerance <= 0.0 {
                return Err(PatchError::InvalidNumber);
            }
            let part = find_part(file, target)
                .or_else(|| {
                    target
                        .split('.')
                        .next()
                        .and_then(|name| find_part(file, name))
                })
                .ok_or_else(|| PatchError::PathNotFound(target.clone()))?;
            let spec = escape_text(&frame.format_spec())?;
            if let Some(existing) = part.member("gdt").and_then(member_expr)
                && matches!(existing.kind, ExprKind::Text(_))
            {
                return Ok(vec![(
                    existing.span.start,
                    existing.span.end,
                    format!("\"{spec}\""),
                )]);
            }
            Ok(vec![insert_before_brace(
                &source.text,
                part,
                &format!("let gdt = \"{spec}\""),
            )?])
        }
        PatchOp::UpdateBomRow {
            part: part_name,
            qty,
            material,
            sku,
        } => {
            let part = find_part(file, part_name)
                .ok_or_else(|| PatchError::PathNotFound(part_name.clone()))?;
            let mut planned = Vec::new();
            let mut extra_lines = Vec::new();
            if let Some(existing) = part.member("qty").and_then(member_expr) {
                planned.push((existing.span.start, existing.span.end, qty.to_string()));
            } else {
                extra_lines.push(format!("let qty = {qty}"));
            }
            if let Some(mat) = material {
                let clean = escape_text(mat)?;
                if let Some(existing) = part.member("material").and_then(member_expr) {
                    planned.push((
                        existing.span.start,
                        existing.span.end,
                        format!("\"{clean}\""),
                    ));
                } else {
                    extra_lines.push(format!("let material = \"{clean}\""));
                }
            }
            if let Some(code) = sku {
                let clean = escape_text(code)?;
                if let Some(existing) = part.member("sku").and_then(member_expr) {
                    planned.push((
                        existing.span.start,
                        existing.span.end,
                        format!("\"{clean}\""),
                    ));
                } else {
                    extra_lines.push(format!("let sku = \"{clean}\""));
                }
            }
            if !extra_lines.is_empty() {
                let joined = extra_lines.join("\n  ");
                planned.push(insert_before_brace(&source.text, part, &joined)?);
            }
            Ok(planned)
        }
    }
}

pub fn apply_patches(source: &Source, ops: &[PatchOp]) -> Result<PatchedSource, PatchError> {
    let (file, reports) = parse(source);
    if !reports.is_empty() {
        let detail = reports
            .iter()
            .map(|report| report.message.as_str())
            .collect::<Vec<_>>()
            .join("; ");
        return Err(PatchError::ParseFailed(detail));
    }
    let mut raw_edits: Vec<(usize, usize, String)> = Vec::new();
    for op in ops {
        raw_edits.extend(plan_raw_edit(source, &file, op)?);
    }
    raw_edits.retain(|(start, end, replacement)| {
        let current = source.text.get(*start..*end).unwrap_or("");
        current != replacement.as_str()
    });
    let mut merged: Vec<(usize, usize, String)> = Vec::new();
    raw_edits.sort_by_key(|(start, end, _)| (*start, *end));
    for (start, end, replacement) in raw_edits {
        if let Some((prev_start, prev_end, prev_rep)) = merged.last_mut() {
            if *prev_start == start && *prev_end == end && start == end {
                prev_rep.push_str(&replacement);
                continue;
            }
            if *prev_start == start && *prev_end == end {
                *prev_rep = replacement;
                continue;
            }
            if *prev_end > start {
                return Err(PatchError::OverlappingSpans(start));
            }
        }
        merged.push((start, end, replacement));
    }
    if merged.is_empty() {
        return Ok(PatchedSource {
            text: source.text.clone(),
            edits: Vec::new(),
            changed: false,
            revision_hash: revision_hash(&source.text),
        });
    }
    let mut out = String::with_capacity(source.text.len() + 64);
    let mut cursor = 0_usize;
    let mut shift: isize = 0;
    let mut edits = Vec::with_capacity(merged.len());
    for (start, end, replacement) in merged {
        let untouched = source.text.get(cursor..start).unwrap_or("");
        out.push_str(untouched);
        let shifted_start =
            usize::try_from(isize::try_from(start).unwrap_or(0) + shift).unwrap_or(out.len());
        out.push_str(&replacement);
        let shifted_end = shifted_start + replacement.len();
        let old_len = isize::try_from(end - start).unwrap_or(0);
        let new_len = isize::try_from(replacement.len()).unwrap_or(0);
        shift += new_len - old_len;
        cursor = end;
        edits.push(SpanEdit {
            start,
            end,
            shifted_start,
            shifted_end,
            replacement,
        });
    }
    out.push_str(source.text.get(cursor..).unwrap_or(""));
    let reparsed = Source::new(source.name.as_str(), out.as_str());
    let (_, after_reports) = parse(&reparsed);
    if !after_reports.is_empty() {
        let detail = after_reports
            .iter()
            .map(|report| report.message.as_str())
            .collect::<Vec<_>>()
            .join("; ");
        return Err(PatchError::ReparseFailed(detail));
    }
    let hash = revision_hash(&out);
    Ok(PatchedSource {
        text: out,
        edits,
        changed: true,
        revision_hash: hash,
    })
}
