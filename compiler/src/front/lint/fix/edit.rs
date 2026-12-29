use crate::front::syntax::Span;

use crate::front::lint::fix::error::RewriteError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextEdit {
    pub span: Span,
    pub replacement: String,
}

impl TextEdit {
    pub fn new(span: Span, replacement: impl Into<String>) -> Self {
        Self {
            span,
            replacement: replacement.into(),
        }
    }
}

fn to_bounds(source: &str, span: Span) -> Result<(usize, usize), RewriteError> {
    if span.start > span.end {
        return Err(RewriteError::InvalidRange {
            start: span.start,
            end: span.end,
        });
    }
    let start = usize::try_from(span.start).map_err(|_overflow| RewriteError::OutOfBounds {
        start: span.start,
        end: span.end,
        source_len: source.len(),
    })?;
    let end = usize::try_from(span.end).map_err(|_overflow| RewriteError::OutOfBounds {
        start: span.start,
        end: span.end,
        source_len: source.len(),
    })?;
    if end > source.len() {
        return Err(RewriteError::OutOfBounds {
            start: span.start,
            end: span.end,
            source_len: source.len(),
        });
    }
    if !source.is_char_boundary(start) {
        return Err(RewriteError::InvalidCharBoundary { offset: span.start });
    }
    if !source.is_char_boundary(end) {
        return Err(RewriteError::InvalidCharBoundary { offset: span.end });
    }
    Ok((start, end))
}

fn spans_overlap(first: Span, second: Span) -> bool {
    if second.start < first.end {
        return true;
    }
    first.is_empty() && second.is_empty() && first.start == second.start
}

fn collect_validated<'a>(
    source: &str,
    edits: &'a [TextEdit],
) -> Result<Vec<(usize, usize, &'a TextEdit)>, RewriteError> {
    let mut sorted = Vec::with_capacity(edits.len());
    for edit in edits {
        let (start, end) = to_bounds(source, edit.span)?;
        sorted.push((start, end, edit));
    }
    sorted.sort_by_key(|(start, end, _edit)| (*start, *end));
    let mut prev: Option<Span> = None;
    for (_, _, edit) in &sorted {
        if let Some(prev_span) = prev
            && spans_overlap(prev_span, edit.span)
        {
            return Err(RewriteError::OverlappingEdits {
                first: prev_span,
                second: edit.span,
            });
        }
        prev = Some(edit.span);
    }
    Ok(sorted)
}

pub fn validate_edits(source: &str, edits: &[TextEdit]) -> Result<Vec<TextEdit>, RewriteError> {
    let validated = collect_validated(source, edits)?;
    Ok(validated
        .into_iter()
        .map(|(_, _, edit)| edit.clone())
        .collect())
}

pub fn apply_edits(source: &str, edits: &[TextEdit]) -> Result<String, RewriteError> {
    if edits.is_empty() {
        return Ok(source.to_owned());
    }
    let sorted = collect_validated(source, edits)?;
    let mut pieces: Vec<&str> = Vec::with_capacity(sorted.len().saturating_mul(2).saturating_add(1));
    let mut tail = source.len();
    let mut extra_len = 0usize;
    let mut removed_len = 0usize;

    for (start, end, edit) in sorted.into_iter().rev() {
        let suffix = source.get(end..tail).ok_or(RewriteError::OutOfBounds {
            start: edit.span.end,
            end: u32::try_from(tail).unwrap_or(u32::MAX),
            source_len: source.len(),
        })?;
        pieces.push(suffix);
        pieces.push(edit.replacement.as_str());
        extra_len = extra_len.saturating_add(edit.replacement.len());
        removed_len = removed_len.saturating_add(end.saturating_sub(start));
        tail = start;
    }

    let prefix = source
        .get(..tail)
        .ok_or(RewriteError::InvalidCharBoundary {
            offset: u32::try_from(tail).unwrap_or(u32::MAX),
        })?;
    pieces.push(prefix);

    let out_len = source
        .len()
        .saturating_sub(removed_len)
        .saturating_add(extra_len);
    let mut out = String::with_capacity(out_len);
    for piece in pieces.iter().rev() {
        out.push_str(piece);
    }
    Ok(out)
}
