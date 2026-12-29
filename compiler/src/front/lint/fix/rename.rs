use crate::front::syntax::{RedElement, RedNode, SyntaxKind, TokenKind, lex, parse};

use crate::front::lint::fix::edit::TextEdit;
use crate::front::lint::fix::error::RewriteError;
use crate::front::lint::fix::output::{RewriteOutput, finalize_rewrite};

fn validate_ident(name: &str) -> Result<(), RewriteError> {
    let tokens = lex(name);
    let mut non_trivia = tokens
        .iter()
        .filter(|tok| !tok.kind.is_trivia() && tok.kind != TokenKind::Eof);
    let Some(first) = non_trivia.next() else {
        return Err(RewriteError::InvalidIdentifier {
            name: name.to_owned(),
            reason: "identifier must not be empty".to_owned(),
        });
    };
    if first.kind != TokenKind::Ident {
        return Err(RewriteError::InvalidIdentifier {
            name: name.to_owned(),
            reason: format!("expected identifier token, found {}", first.kind.describe()),
        });
    }
    if non_trivia.next().is_some() {
        return Err(RewriteError::InvalidIdentifier {
            name: name.to_owned(),
            reason: "identifier must be a single token".to_owned(),
        });
    }
    Ok(())
}

fn collect_rename_edits(
    node: &RedNode,
    source: &str,
    old_name: &str,
    new_name: &str,
    in_fit_spec: &mut bool,
    prev_non_trivia: &mut Option<TokenKind>,
    edits: &mut Vec<TextEdit>,
) {
    let kind = node.kind();
    if kind == SyntaxKind::UnitExpr {
        return;
    }

    let is_fit_node = kind == SyntaxKind::FitExpr;
    let saved_fit = *in_fit_spec;
    let mut local_fit = saved_fit;

    for child in node.children() {
        match child {
            RedElement::Node(child_node) => {
                collect_rename_edits(
                    &child_node,
                    source,
                    old_name,
                    new_name,
                    &mut local_fit,
                    prev_non_trivia,
                    edits,
                );
            }
            RedElement::Token(tok) => {
                let tk = tok.token.kind();
                if tk.is_trivia() {
                    continue;
                }
                if is_fit_node && tk == TokenKind::At {
                    local_fit = true;
                }
                let skip_after_dot_or_hash = matches!(
                    *prev_non_trivia,
                    Some(TokenKind::Dot | TokenKind::Hash)
                );
                if tk == TokenKind::Ident
                    && !local_fit
                    && !skip_after_dot_or_hash
                    && tok.span.slice(source) == old_name
                {
                    edits.push(TextEdit::new(tok.span, new_name));
                }
                *prev_non_trivia = Some(tk);
            }
        }
    }

    if !is_fit_node {
        *in_fit_spec = local_fit;
    }
}

pub fn rename_ident_tokens(
    source: &str,
    old_name: &str,
    new_name: &str,
) -> Result<RewriteOutput, RewriteError> {
    validate_ident(old_name)?;
    validate_ident(new_name)?;
    let parsed = parse(source);
    if old_name == new_name {
        return finalize_rewrite(source, &parsed, &[]);
    }
    let root = parsed.green.red();
    let mut edits = Vec::new();
    let mut in_fit_spec = false;
    let mut prev_non_trivia = None;
    collect_rename_edits(
        &root,
        source,
        old_name,
        new_name,
        &mut in_fit_spec,
        &mut prev_non_trivia,
        &mut edits,
    );
    finalize_rewrite(source, &parsed, &edits)
}
