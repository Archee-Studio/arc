use std::sync::Arc;

use thiserror::Error;

use crate::front::syntax::ast::File;
use crate::front::syntax::green::GreenNode;
use crate::front::syntax::span::Span;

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
