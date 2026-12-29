use std::sync::Arc;

use thiserror::Error;

use crate::syntax::ast::File;
use crate::syntax::green::GreenNode;
use crate::syntax::span::Span;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("{message} at {span:?}")]
pub struct ParseError {
    pub message: String,
    pub span: Span,
}

impl ParseError {
    pub fn new(message: impl Into<String>, span: Span) -> Self {
        Self {
            message: message.into(),
            span,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ParseOutput {
    pub file: File,
    pub green: Arc<GreenNode>,
    pub errors: Vec<ParseError>,
}

impl ParseOutput {
    pub fn is_ok(&self) -> bool {
        self.errors.is_empty()
    }
}
