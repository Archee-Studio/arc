mod band;
mod code;
use crate::text::Lines as _;
use band::LIMIT;
pub use code::{CODES, DiagnosticCode, classify_code, classify_note, extract_chain, lookup_code};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::lexer::Span;

#[derive(Debug, PartialEq, Eq)]
pub struct Source {
    pub name: String,
    pub text: String,
}

#[must_use]
pub fn slashed(path: &str) -> std::borrow::Cow<'_, str> {
    if cfg!(windows) && path.contains('\\') {
        path.replace('\\', "/").into()
    } else {
        path.into()
    }
}

impl Source {
    #[must_use]
    pub fn new(name: impl Into<String>, text: impl Into<String>) -> Arc<Self> {
        Arc::new(Self {
            name: slashed(&name.into()).into_owned(),
            text: text.into(),
        })
    }

    fn place(&self, offset: usize) -> (usize, &str) {
        let before = self.text.get(..offset).unwrap_or(&self.text);
        let start = before.rfind('\n').map_or(0, |index| index + 1);
        let column = before.get(start..).map_or(0, |text| text.chars().count()) + 1;
        let text = self
            .text
            .get(start..)
            .and_then(|tail| tail.lines().next())
            .unwrap_or("");
        (column, text)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MachineFix {
    pub title: String,
    pub file: String,
    pub start: usize,
    pub end: usize,
    pub replacement: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Report {
    pub file: String,
    pub line: usize,
    pub column: usize,
    pub width: usize,
    pub text: String,
    pub message: String,
    pub fix: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<&'static str>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub chain: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fixes: Vec<MachineFix>,
}

pub(crate) struct Reporter<'a> {
    pub(crate) source: &'a Source,
    through: usize,
    breaks: Vec<usize>,
}

impl<'a> Reporter<'a> {
    pub(crate) fn new(source: &'a Source) -> Self {
        Self {
            source,
            through: 0,
            breaks: Vec::new(),
        }
    }

    pub(crate) fn report(
        &mut self,
        span: Span,
        message: impl Into<String>,
        fix: impl Into<String>,
    ) -> Report {
        let text = &self.source.text;
        let offset = text.get(..span.start).map_or(text.len(), str::len);
        let prior = if let Some(next) = text.get(self.through..offset) {
            self.breaks
                .extend(next.match_indices('\n').map(|(at, _)| self.through + at));
            self.through = offset;
            self.breaks.len()
        } else {
            self.breaks.partition_point(|at| *at < offset)
        };
        Report::at(self.source, span, prior + 1, message, fix)
    }
}

impl Report {
    #[must_use]
    pub fn new(
        source: &Source,
        span: Span,
        message: impl Into<String>,
        fix: impl Into<String>,
    ) -> Self {
        let before = source.text.get(..span.start).unwrap_or(&source.text);
        Self::at(source, span, before.matches('\n').count() + 1, message, fix)
    }

    #[must_use]
    pub fn with_code(mut self, code: &'static str) -> Self {
        self.code = Some(code);
        self
    }

    #[must_use]
    pub fn with_chain(mut self, chain: Vec<String>) -> Self {
        self.chain = chain;
        self
    }

    #[must_use]
    pub fn with_fix(mut self, fix: MachineFix) -> Self {
        self.fixes.push(fix);
        self
    }

    #[must_use]
    pub fn with_fixes(mut self, fixes: impl IntoIterator<Item = MachineFix>) -> Self {
        self.fixes.extend(fixes);
        self
    }

    fn at(
        source: &Source,
        span: Span,
        line: usize,
        message: impl Into<String>,
        fix: impl Into<String>,
    ) -> Self {
        let (column, text) = source.place(span.start);
        let width = source
            .text
            .get(span.start..span.end)
            .map_or(1, |found| {
                found.lines().next().unwrap_or("").chars().count()
            })
            .max(1);
        let message = message.into();
        let code = classify_code(&message);
        let chain = extract_chain(&message);
        Self {
            file: source.name.clone(),
            line,
            column,
            width,
            text: text.to_owned(),
            message,
            fix: fix.into(),
            code,
            chain,
            fixes: Vec::new(),
        }
    }

    #[must_use]
    pub fn show(&self) -> String {
        let tag = self
            .code
            .map_or_else(String::new, |code| format!("[{code}] "));
        let mut out = format!(
            "{}:{}:{} {tag}{}\n",
            self.file, self.line, self.column, self.message
        );
        if !self.text.trim().is_empty() {
            let lead = " ".repeat(self.column - 1);
            let mark = "^".repeat(self.width);
            out.line(format_args!("    {}\n    {lead}{mark}", self.text));
        }
        if !self.chain.is_empty() {
            out.line(format_args!("    trace: {}", self.chain.join(" -> ")));
        }
        if !self.fix.is_empty() {
            out.line(format_args!("    fix: {}", self.fix));
        }
        out
    }
}

fn distance(mut word: &[char], name: &str, limit: usize) -> Option<usize> {
    let mut chars = name.chars().peekable();
    while let Some((head, tail)) = word.split_first() {
        if chars.next_if_eq(head).is_none() {
            break;
        }
        word = tail;
    }
    if word.is_empty() {
        let extra = chars.take(limit + 1).count();
        return (extra <= limit).then_some(extra);
    }
    let far = limit + 1;
    let mut row = [far; 2 * LIMIT + 3];
    let center = limit + 1;
    for j in 0..=limit.min(word.len()) {
        *row.get_mut(center + j)? = j;
    }
    let mut length = 0;
    for ch in chars {
        length += 1;
        if length > word.len() + limit {
            return None;
        }
        let mut next = [far; 2 * LIMIT + 3];
        let mut best = far;
        for j in length.saturating_sub(limit)..=word.len().min(length + limit) {
            let k = band::column(limit, length, j);
            let cost = if j == 0 {
                length
            } else {
                band::cost(
                    *row.get(k + 1)?,
                    *next.get(k - 1)?,
                    *row.get(k)?,
                    *word.get(j - 1)?,
                    ch,
                )
            };
            *next.get_mut(k)? = cost;
            best = best.min(cost);
        }
        if best > limit {
            return None;
        }
        row = next;
    }
    if word.len().abs_diff(length) > limit {
        return None;
    }
    let cost = *row.get(band::column(limit, length, word.len()))?;
    (cost <= limit).then_some(cost)
}

#[must_use]
pub fn nearest_within<'a>(
    word: &str,
    known: impl IntoIterator<Item = &'a str>,
    limit: usize,
) -> Option<&'a str> {
    let limit = limit.clamp(1, LIMIT);
    let word: Vec<_> = word.chars().collect();
    known
        .into_iter()
        .filter_map(|name| distance(&word, name, limit).map(|cost| (cost, name)))
        .min()
        .map(|(_, name)| name)
}

#[must_use]
pub fn nearest<'a>(word: &str, known: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    let limit = (word.len() / 3).clamp(1, LIMIT);
    nearest_within(word, known, limit)
}

#[cfg(test)]
#[path = "report.test.rs"]
mod tests;
