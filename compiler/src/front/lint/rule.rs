use std::fmt;

use arc_sys::io::{Diagnostic, Severity, VecSink};

use crate::front::lint::LintError;

pub(crate) const RULE_COUNT: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LintRuleId {
    MissingHeader,
    UnsettledAssumption,
    UndatedNormCitation,
    UnusedPrivateBinding,
    DuplicateConnection,
    UnconstrainedSolveVar,
    EmptyInvariantBlock,
    MagicFloatApprox,
}

impl LintRuleId {
    pub const ALL: [Self; RULE_COUNT] = [
        Self::MissingHeader,
        Self::UnsettledAssumption,
        Self::UndatedNormCitation,
        Self::UnusedPrivateBinding,
        Self::DuplicateConnection,
        Self::UnconstrainedSolveVar,
        Self::EmptyInvariantBlock,
        Self::MagicFloatApprox,
    ];

    pub const fn code(self) -> &'static str {
        match self {
            Self::MissingHeader => "ARC-L001",
            Self::UnsettledAssumption => "ARC-L002",
            Self::UndatedNormCitation => "ARC-L003",
            Self::UnusedPrivateBinding => "ARC-L004",
            Self::DuplicateConnection => "ARC-L005",
            Self::UnconstrainedSolveVar => "ARC-L006",
            Self::EmptyInvariantBlock => "ARC-L007",
            Self::MagicFloatApprox => "ARC-L008",
        }
    }

    pub const fn index(self) -> usize {
        match self {
            Self::MissingHeader => 0,
            Self::UnsettledAssumption => 1,
            Self::UndatedNormCitation => 2,
            Self::UnusedPrivateBinding => 3,
            Self::DuplicateConnection => 4,
            Self::UnconstrainedSolveVar => 5,
            Self::EmptyInvariantBlock => 6,
            Self::MagicFloatApprox => 7,
        }
    }

    pub const fn default_level(self) -> RuleLevel {
        match self {
            Self::MissingHeader
            | Self::UnsettledAssumption
            | Self::UndatedNormCitation
            | Self::UnusedPrivateBinding
            | Self::DuplicateConnection
            | Self::UnconstrainedSolveVar
            | Self::EmptyInvariantBlock
            | Self::MagicFloatApprox => RuleLevel::Warn,
        }
    }

    pub fn from_code(code: &str) -> Result<Self, LintError> {
        match code {
            "ARC-L001" => Ok(Self::MissingHeader),
            "ARC-L002" => Ok(Self::UnsettledAssumption),
            "ARC-L003" => Ok(Self::UndatedNormCitation),
            "ARC-L004" => Ok(Self::UnusedPrivateBinding),
            "ARC-L005" => Ok(Self::DuplicateConnection),
            "ARC-L006" => Ok(Self::UnconstrainedSolveVar),
            "ARC-L007" => Ok(Self::EmptyInvariantBlock),
            "ARC-L008" => Ok(Self::MagicFloatApprox),
            other => Err(LintError::UnknownRuleCode(other.to_owned())),
        }
    }
}

impl fmt::Display for LintRuleId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RuleLevel {
    Allow,
    Warn,
    Deny,
}

impl RuleLevel {
    pub const fn to_severity(self) -> Option<Severity> {
        match self {
            Self::Allow => None,
            Self::Warn => Some(Severity::Warning),
            Self::Deny => Some(Severity::Error),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LintConfig {
    levels: [RuleLevel; RULE_COUNT],
    pub strict_release: bool,
}

impl Default for LintConfig {
    fn default() -> Self {
        Self::new()
    }
}

impl LintConfig {
    pub const fn new() -> Self {
        Self {
            levels: [RuleLevel::Warn; RULE_COUNT],
            strict_release: false,
        }
    }

    pub const fn strict_release() -> Self {
        Self {
            levels: [RuleLevel::Warn; RULE_COUNT],
            strict_release: true,
        }
    }

    pub const fn level_of(&self, rule: LintRuleId) -> RuleLevel {
        slot_get(&self.levels, rule)
    }

    pub fn set_rule(&mut self, rule: LintRuleId, level: RuleLevel) {
        *slot_get_mut(&mut self.levels, rule) = level;
    }

    pub fn with_rule(mut self, rule: LintRuleId, level: RuleLevel) -> Self {
        self.set_rule(rule, level);
        self
    }

    pub const fn with_strict_release(mut self, strict: bool) -> Self {
        self.strict_release = strict;
        self
    }

    pub const fn effective_severity(&self, rule: LintRuleId) -> Option<Severity> {
        if self.strict_release
            && matches!(
                rule,
                LintRuleId::UnsettledAssumption | LintRuleId::UndatedNormCitation
            )
        {
            return Some(Severity::Error);
        }
        self.level_of(rule).to_severity()
    }
}

pub(crate) const fn slot_get<T: Copy>(slots: &[T; RULE_COUNT], rule: LintRuleId) -> T {
    match rule {
        LintRuleId::MissingHeader => slots[0],
        LintRuleId::UnsettledAssumption => slots[1],
        LintRuleId::UndatedNormCitation => slots[2],
        LintRuleId::UnusedPrivateBinding => slots[3],
        LintRuleId::DuplicateConnection => slots[4],
        LintRuleId::UnconstrainedSolveVar => slots[5],
        LintRuleId::EmptyInvariantBlock => slots[6],
        LintRuleId::MagicFloatApprox => slots[7],
    }
}

pub(crate) const fn slot_get_mut<T>(slots: &mut [T; RULE_COUNT], rule: LintRuleId) -> &mut T {
    match rule {
        LintRuleId::MissingHeader => &mut slots[0],
        LintRuleId::UnsettledAssumption => &mut slots[1],
        LintRuleId::UndatedNormCitation => &mut slots[2],
        LintRuleId::UnusedPrivateBinding => &mut slots[3],
        LintRuleId::DuplicateConnection => &mut slots[4],
        LintRuleId::UnconstrainedSolveVar => &mut slots[5],
        LintRuleId::EmptyInvariantBlock => &mut slots[6],
        LintRuleId::MagicFloatApprox => &mut slots[7],
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LintFinding {
    pub rule: LintRuleId,
    pub diagnostic: Diagnostic,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LintReport {
    pub findings: Vec<LintFinding>,
    pub counts: [usize; RULE_COUNT],
    pub error_count: usize,
    pub warning_count: usize,
    pub parse_error_count: usize,
}

impl Default for LintReport {
    fn default() -> Self {
        Self::new()
    }
}

impl LintReport {
    pub const fn new() -> Self {
        Self {
            findings: Vec::new(),
            counts: [0; RULE_COUNT],
            error_count: 0,
            warning_count: 0,
            parse_error_count: 0,
        }
    }

    pub const fn count_of(&self, rule: LintRuleId) -> usize {
        slot_get(&self.counts, rule)
    }

    pub fn diagnostics(&self) -> Vec<Diagnostic> {
        self.findings.iter().map(|f| f.diagnostic.clone()).collect()
    }

    pub fn into_sink(self) -> VecSink {
        let mut sink = VecSink::new();
        for finding in self.findings {
            use arc_sys::io::DiagSink;
            sink.emit(finding.diagnostic);
        }
        sink
    }

    pub const fn has_errors(&self) -> bool {
        self.error_count > 0
    }

    pub fn total_findings(&self) -> usize {
        self.findings.len()
    }

    pub(crate) fn push(&mut self, rule: LintRuleId, diagnostic: Diagnostic) {
        match diagnostic.severity {
            Severity::Error => self.error_count = self.error_count.saturating_add(1),
            Severity::Warning => self.warning_count = self.warning_count.saturating_add(1),
            Severity::Note | Severity::Help => {}
        }
        let slot = slot_get_mut(&mut self.counts, rule);
        *slot = slot.saturating_add(1);
        self.findings.push(LintFinding { rule, diagnostic });
    }
}
