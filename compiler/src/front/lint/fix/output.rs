use crate::front::syntax::{ParseOutput, parse};

use crate::front::lint::fix::edit::{TextEdit, apply_edits};
use crate::front::lint::fix::error::RewriteError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RewriteOutput {
    pub rewritten: String,
    pub edit_count: usize,
    pub old_green_hash: u64,
    pub new_green_hash: u64,
    pub reparse_errors: usize,
}

pub(crate) fn finalize_rewrite(
    source: &str,
    old_parsed: &ParseOutput,
    edits: &[TextEdit],
) -> Result<RewriteOutput, RewriteError> {
    let rewritten = apply_edits(source, edits)?;
    let new_parsed = parse(&rewritten);
    let reparse_errors = new_parsed.errors.len();
    if reparse_errors > 0 {
        let message = new_parsed
            .errors
            .first()
            .map_or_else(|| "unknown parse error".to_owned(), |err| err.to_string());
        return Err(RewriteError::ReparseFailed {
            error_count: reparse_errors,
            message,
        });
    }
    Ok(RewriteOutput {
        rewritten,
        edit_count: edits.len(),
        old_green_hash: old_parsed.green.green_hash(),
        new_green_hash: new_parsed.green.green_hash(),
        reparse_errors,
    })
}
