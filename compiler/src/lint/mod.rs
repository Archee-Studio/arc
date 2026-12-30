use thiserror::Error;

mod expr_refs;
pub mod fix;
mod ratchet;
mod rule;
mod unsourced;
mod walk;
mod walk_expr;
mod walk_origin;
mod walk_scope;
mod walk_stmt;

pub use fix::{
    RewriteError, RewriteOutput, TextEdit, apply_edits, pin_norm_edition, rename_ident_tokens,
    validate_edits,
};
pub use ratchet::{RatchetBudget, RatchetVerdict, RuleDelta, compare_ratchet};
pub use rule::{LintConfig, LintFinding, LintReport, LintRuleId, RuleLevel};
pub use unsourced::{Unsourced, unsourced};
pub use walk::{lint_file, lint_named_file};

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum LintError {
    #[error("unknown lint rule code: {0}")]
    UnknownRuleCode(String),
    #[error("ratchet regression across {count} rule(s)")]
    RatchetRegressed { count: usize },
}
