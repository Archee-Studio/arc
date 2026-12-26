use std::borrow::Cow;

use arc_syntax::{Report, Span};
use lsp_types::{Position, Range};

fn number(size: usize) -> u32 {
    u32::try_from(size).unwrap_or(u32::MAX)
}

fn wide(text: &str) -> u32 {
    if text.is_ascii() {
        number(text.len())
    } else {
        number(text.encode_utf16().count())
    }
}

pub(crate) fn line_starts(text: &str) -> Vec<usize> {
    let bytes = text.as_bytes();
    let mut starts = Vec::with_capacity(bytes.len() / 28 + 2);
    starts.push(0);
    let mut base = 0_usize;
    let (chunks, rem) = bytes.as_chunks::<8>();
    let mask = 0x0A0A_0A0A_0A0A_0A0A_u64;
    let lo = 0x0101_0101_0101_0101_u64;
    let hi = 0x8080_8080_8080_8080_u64;
    for &arr in chunks {
        let word = u64::from_le_bytes(arr);
        let x = word ^ mask;
        let mut hit = x.wrapping_sub(lo) & !x & hi;
        while hit != 0 {
            let idx = usize::try_from(hit.trailing_zeros() / 8).unwrap_or(0);
            starts.push(base + idx + 1);
            hit &= hit - 1;
        }
        base += 8;
    }
    for (at, byte) in rem.iter().enumerate() {
        if *byte == b'\n' {
            starts.push(base + at + 1);
        }
    }
    starts
}

#[derive(Debug)]
pub(crate) struct Lines<'t> {
    text: &'t str,
    starts: Cow<'t, [usize]>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct LineCursor<'l, 't> {
    lines: &'l Lines<'t>,
    line: usize,
    byte_at: usize,
    col: u32,
    line_end: usize,
    ascii: u8,
}

impl<'t> Lines<'t> {
    pub(crate) fn new(text: &'t str) -> Self {
        Self {
            text,
            starts: Cow::Owned(line_starts(text)),
        }
    }

    pub(crate) fn from_starts(text: &'t str, starts: &'t [usize]) -> Self {
        Self {
            text,
            starts: Cow::Borrowed(starts),
        }
    }

    fn line(&self, index: usize) -> (usize, &'t str) {
        let Some(start) = self.starts.get(index).copied() else {
            return (self.text.len(), "");
        };
        let end = self.starts.get(index + 1).copied();
        let line = self.text.get(start..end.unwrap_or(self.text.len()));
        (start, line.unwrap_or("").trim_end_matches(['\n', '\r']))
    }

    fn is_line_ascii(&self, start: usize, end: usize) -> u8 {
        u8::from(self.text.get(start..end).is_some_and(str::is_ascii))
    }

    pub(crate) fn cursor(&self) -> LineCursor<'_, 't> {
        let line_end = self.starts.get(1).copied().unwrap_or(self.text.len());
        LineCursor {
            lines: self,
            line: 0,
            byte_at: 0,
            col: 0,
            line_end,
            ascii: self.is_line_ascii(0, line_end),
        }
    }

    pub(crate) fn offset(&self, position: Position) -> usize {
        let (start, line) = self.line(usize::try_from(position.line).unwrap_or(usize::MAX));
        if line.is_ascii() {
            let want = usize::try_from(position.character).unwrap_or(line.len());
            return start + want.min(line.len());
        }
        let mut left = position.character;
        for (at, c) in line.char_indices() {
            let size = number(c.len_utf16());
            if left < size {
                return start + at;
            }
            left -= size;
        }
        start + line.len()
    }

    pub(crate) fn position(&self, offset: usize) -> Position {
        let offset = offset.min(self.text.len());
        let index = self
            .starts
            .partition_point(|start| *start <= offset)
            .saturating_sub(1);
        let start = self.starts.get(index).copied().unwrap_or(0);
        Position::new(
            number(index),
            wide(self.text.get(start..offset).unwrap_or("")),
        )
    }

    pub(crate) fn range(&self, span: Span) -> Range {
        Range::new(self.position(span.start), self.position(span.end))
    }

    pub(crate) fn whole(&self, line: usize) -> Range {
        let (start, text) = self.line(line.saturating_sub(1));
        let lead = text.len() - text.trim_start().len();
        self.range(Span {
            start: start + lead,
            end: start + text.len(),
        })
    }
}

impl LineCursor<'_, '_> {
    pub(crate) fn position(&mut self, offset: usize) -> Position {
        let total = self.lines.text.len();
        let clamped = offset.min(total);
        if clamped < self.byte_at {
            let index = self
                .lines
                .starts
                .partition_point(|start| *start <= clamped)
                .saturating_sub(1);
            let ls = self.lines.starts.get(index).copied().unwrap_or(0);
            let le = self.lines.starts.get(index + 1).copied().unwrap_or(total);
            self.line = index;
            self.byte_at = clamped;
            self.line_end = le;
            self.ascii = self.lines.is_line_ascii(ls, le);
            self.col = if self.ascii == 1 {
                number(clamped.saturating_sub(ls))
            } else {
                wide(self.lines.text.get(ls..clamped).unwrap_or(""))
            };
            return Position::new(number(self.line), self.col);
        }
        while clamped >= self.line_end && self.line + 1 < self.lines.starts.len() {
            self.line += 1;
            let ls = self.lines.starts.get(self.line).copied().unwrap_or(total);
            let le = self
                .lines
                .starts
                .get(self.line + 1)
                .copied()
                .unwrap_or(total);
            self.byte_at = ls;
            self.col = 0;
            self.line_end = le;
            self.ascii = self.lines.is_line_ascii(ls, le);
        }
        let delta = if self.ascii == 1 {
            number(clamped.saturating_sub(self.byte_at))
        } else {
            wide(self.lines.text.get(self.byte_at..clamped).unwrap_or(""))
        };
        self.byte_at = clamped;
        self.col = self.col.saturating_add(delta);
        Position::new(number(self.line), self.col)
    }
}

pub(crate) fn reported(report: &Report) -> Range {
    let line = number(report.line.saturating_sub(1));
    let trimmed = report.text.trim_end_matches(['\r', '\n']);
    if trimmed.is_ascii() {
        let len = number(trimmed.len());
        let start = number(report.column.saturating_sub(1)).min(len);
        let end = start.saturating_add(number(report.width)).min(len);
        return Range::new(Position::new(line, start), Position::new(line, end));
    }
    let mut chars = trimmed.chars();
    let mut units = |count| number(chars.by_ref().take(count).map(char::len_utf16).sum());
    let start = units(report.column.saturating_sub(1));
    let end = start.saturating_add(units(report.width));
    Range::new(Position::new(line, start), Position::new(line, end))
}

pub(crate) fn slice(text: &str, span: Span) -> &str {
    text.get(span.start..span.end).unwrap_or("")
}

#[cfg(test)]
#[path = "text.test.rs"]
mod tests;
