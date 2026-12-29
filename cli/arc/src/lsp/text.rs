use arc_compiler::syntax::Span as SyntaxSpan;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, PartialOrd, Ord)]
pub struct Position {
    pub line: u32,
    pub col: u32,
}

impl Position {
    pub const fn new(line: u32, col: u32) -> Self {
        Self { line, col }
    }

    pub const fn from_lsp(line: u32, character: u32) -> Self {
        Self {
            line: line.saturating_add(1),
            col: character.saturating_add(1),
        }
    }

    pub const fn to_lsp(self) -> (u32, u32) {
        (self.line.saturating_sub(1), self.col.saturating_sub(1))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct SymbolSpan {
    pub start: u32,
    pub end: u32,
    pub line: u32,
    pub col: u32,
    pub end_line: u32,
    pub end_col: u32,
}

impl SymbolSpan {
    pub fn from_syntax(span: SyntaxSpan, index: &LineIndex) -> Self {
        let start_pos = index.position_at(span.start);
        let end_pos = index.position_at(span.end);
        Self {
            start: span.start,
            end: span.end,
            line: start_pos.line,
            col: start_pos.col,
            end_line: end_pos.line,
            end_col: end_pos.col,
        }
    }

    pub const fn contains_offset(self, offset: u32) -> bool {
        offset >= self.start && offset <= self.end
    }

    pub const fn contains_pos(self, pos: Position) -> bool {
        let after_start =
            pos.line > self.line || (pos.line == self.line && pos.col >= self.col);
        let before_end =
            pos.line < self.end_line || (pos.line == self.end_line && pos.col <= self.end_col);
        after_start && before_end
    }

    pub const fn width(self) -> u32 {
        self.end.saturating_sub(self.start)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineIndex {
    line_starts: Vec<usize>,
    line_ends: Vec<usize>,
    utf16_lines: Vec<(usize, Vec<(usize, usize)>)>,
    text_len: usize,
}

impl LineIndex {
    pub fn build(source: &str) -> Self {
        let bytes = source.as_bytes();
        let mut line_starts = vec![0usize];
        for (idx, b) in bytes.iter().enumerate() {
            if *b == b'\n' {
                line_starts.push(idx.saturating_add(1));
            }
        }
        let mut line_ends = Vec::with_capacity(line_starts.len());
        let mut utf16_lines = Vec::new();
        for (line_idx, &start) in line_starts.iter().enumerate() {
            let next_start = line_starts
                .get(line_idx.saturating_add(1))
                .copied()
                .unwrap_or(source.len());
            let mut end = next_start;
            if end > start && bytes.get(end.saturating_sub(1)).copied() == Some(b'\n') {
                end = end.saturating_sub(1);
                if end > start && bytes.get(end.saturating_sub(1)).copied() == Some(b'\r') {
                    end = end.saturating_sub(1);
                }
            }
            line_ends.push(end);
            if let Some(slice) = source.get(start..end)
                && !slice.is_ascii()
            {
                let mut points = Vec::new();
                let mut utf16: usize = 0;
                for (byte_rel, ch) in slice.char_indices() {
                    points.push((byte_rel, utf16));
                    utf16 = utf16.saturating_add(ch.len_utf16());
                }
                points.push((slice.len(), utf16));
                utf16_lines.push((line_idx, points));
            }
        }
        Self {
            line_starts,
            line_ends,
            utf16_lines,
            text_len: source.len(),
        }
    }

    pub fn line_count(&self) -> usize {
        self.line_starts.len()
    }

    fn utf16_col_for_byte(&self, line_idx: usize, byte_rel: usize) -> usize {
        if let Ok(pos) = self
            .utf16_lines
            .binary_search_by_key(&line_idx, |&(idx, _)| idx)
            && let Some((_, points)) = self.utf16_lines.get(pos)
        {
            return match points.binary_search_by_key(&byte_rel, |&(b, _)| b) {
                Ok(i) => points.get(i).map_or(0, |&(_, u)| u),
                Err(insert) => {
                    let prev = insert.saturating_sub(1);
                    points.get(prev).map_or(0, |&(_, u)| u)
                }
            };
        }
        byte_rel
    }

    fn byte_offset_for_col(&self, line_idx: usize, col: u32) -> usize {
        let start = self.line_starts.get(line_idx).copied().unwrap_or(0);
        let content_end = self
            .line_ends
            .get(line_idx)
            .copied()
            .unwrap_or(self.text_len);
        let utf16_target = usize::try_from(col.saturating_sub(1)).unwrap_or(0);
        let byte_rel = if let Ok(pos) = self
            .utf16_lines
            .binary_search_by_key(&line_idx, |&(idx, _)| idx)
            && let Some((_, points)) = self.utf16_lines.get(pos)
        {
            match points.binary_search_by_key(&utf16_target, |&(_, u)| u) {
                Ok(i) => points.get(i).map_or(0, |&(b, _)| b),
                Err(insert) => {
                    let prev = insert.saturating_sub(1);
                    points.get(prev).map_or(0, |&(b, _)| b)
                }
            }
        } else {
            utf16_target
        };
        start.saturating_add(byte_rel).min(content_end)
    }

    pub fn position_at(&self, offset: u32) -> Position {
        let target = usize::try_from(offset)
            .unwrap_or(self.text_len)
            .min(self.text_len);
        let line_idx = match self.line_starts.binary_search(&target) {
            Ok(i) => i,
            Err(insert) => insert.saturating_sub(1),
        };
        let start = self.line_starts.get(line_idx).copied().unwrap_or(0);
        let content_end = self
            .line_ends
            .get(line_idx)
            .copied()
            .unwrap_or(self.text_len);
        let byte_rel = target.min(content_end).saturating_sub(start);
        let utf16_rel = self.utf16_col_for_byte(line_idx, byte_rel);
        let line = u32::try_from(line_idx.saturating_add(1)).unwrap_or(u32::MAX);
        let col = u32::try_from(utf16_rel.saturating_add(1)).unwrap_or(u32::MAX);
        Position::new(line, col)
    }

    pub fn offset_at(&self, line: u32, col: u32) -> Option<u32> {
        let line_idx = usize::try_from(line.checked_sub(1)?).ok()?;
        if line_idx >= self.line_starts.len() {
            return None;
        }
        u32::try_from(self.byte_offset_for_col(line_idx, col)).ok()
    }

    pub fn offset_at_clamped(&self, line: u32, col: u32) -> usize {
        let line_idx = usize::try_from(line.saturating_sub(1)).unwrap_or(0);
        if line_idx >= self.line_starts.len() {
            return self.text_len;
        }
        self.byte_offset_for_col(line_idx, col)
    }

    pub fn end_position(&self) -> Position {
        let end_u32 = u32::try_from(self.text_len).unwrap_or(u32::MAX);
        self.position_at(end_u32)
    }

    pub fn prefix_before<'a>(&self, source: &'a str, line: u32, col: u32) -> &'a str {
        let line_idx = usize::try_from(line.saturating_sub(1)).unwrap_or(0);
        let Some(&line_start) = self.line_starts.get(line_idx) else {
            return "";
        };
        let target = self.byte_offset_for_col(line_idx, col).min(source.len());
        let start = line_start.min(target);
        source.get(start..target).unwrap_or("")
    }

    pub fn apply_range_edit(
        &self,
        source: &str,
        start: Position,
        end: Position,
        replacement: &str,
    ) -> Option<String> {
        let start_off = self.offset_at_clamped(start.line, start.col).min(source.len());
        let end_off = self.offset_at_clamped(end.line, end.col).min(source.len());
        if start_off > end_off {
            return None;
        }
        let prefix = source.get(..start_off)?;
        let suffix = source.get(end_off..)?;
        let mut out = String::with_capacity(
            prefix
                .len()
                .saturating_add(replacement.len())
                .saturating_add(suffix.len()),
        );
        out.push_str(prefix);
        out.push_str(replacement);
        out.push_str(suffix);
        Some(out)
    }
}
