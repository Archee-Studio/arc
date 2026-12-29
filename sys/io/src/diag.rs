use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Error,
    Warning,
    Note,
    Help,
}

impl Severity {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warning => "warning",
            Self::Note => "note",
            Self::Help => "help",
        }
    }
}

impl fmt::Display for Severity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    pub file: String,
    pub start: usize,
    pub end: usize,
    pub line: u32,
    pub col: u32,
}

impl Span {
    pub fn new(
        file: impl Into<String>,
        start: usize,
        end: usize,
        line: u32,
        col: u32,
    ) -> Self {
        Self {
            file: file.into(),
            start,
            end,
            line,
            col,
        }
    }
}

impl fmt::Display for Span {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}:{}", self.file, self.line, self.col)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fix {
    pub span: Span,
    pub replacement: String,
    pub description: String,
}

impl Fix {
    pub fn new(
        span: Span,
        replacement: impl Into<String>,
        description: impl Into<String>,
    ) -> Self {
        Self {
            span,
            replacement: replacement.into(),
            description: description.into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub severity: Severity,
    pub code: String,
    pub span: Option<Span>,
    pub message: String,
    pub fix: Option<Fix>,
}

impl Diagnostic {
    pub fn new(
        severity: Severity,
        code: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            severity,
            code: code.into(),
            span: None,
            message: message.into(),
            fix: None,
        }
    }

    pub fn with_span(mut self, span: Span) -> Self {
        self.span = Some(span);
        self
    }

    pub fn with_fix(mut self, fix: Fix) -> Self {
        self.fix = Some(fix);
        self
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}[{}]: {}", self.severity, self.code, self.message)?;
        if let Some(span) = &self.span {
            write!(f, "\n  --> {span}")?;
        }
        if let Some(fix) = &self.fix {
            write!(f, "\n  = fix: {} (`{}`)", fix.description, fix.replacement)?;
        }
        Ok(())
    }
}

pub trait DiagSink {
    fn emit(&mut self, diag: Diagnostic);
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VecSink {
    items: Vec<Diagnostic>,
}

impl VecSink {
    pub const fn new() -> Self {
        Self { items: Vec::new() }
    }

    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.items
    }

    pub fn into_diagnostics(self) -> Vec<Diagnostic> {
        self.items
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }

    pub fn has_errors(&self) -> bool {
        self.items
            .iter()
            .any(|diag| diag.severity == Severity::Error)
    }

    pub fn error_count(&self) -> usize {
        self.items
            .iter()
            .filter(|diag| diag.severity == Severity::Error)
            .count()
    }

    pub fn warning_count(&self) -> usize {
        self.items
            .iter()
            .filter(|diag| diag.severity == Severity::Warning)
            .count()
    }

    pub fn format_all(&self) -> String {
        let mut out = String::new();
        for (idx, diag) in self.items.iter().enumerate() {
            if idx > 0 {
                out.push('\n');
            }
            out.push_str(&diag.to_string());
        }
        out
    }
}

impl DiagSink for VecSink {
    fn emit(&mut self, diag: Diagnostic) {
        self.items.push(diag);
    }
}
