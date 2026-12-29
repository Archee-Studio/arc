use crate::front::provenance::parse_norm_ref;
use crate::front::syntax::{RedElement, RedNode, Span, SyntaxKind, TokenKind, parse};

use crate::front::lint::fix::edit::TextEdit;
use crate::front::lint::fix::error::RewriteError;
use crate::front::lint::fix::output::{RewriteOutput, finalize_rewrite};

fn validate_edition(edition: &str) -> Result<&str, RewriteError> {
    let trimmed = edition.trim();
    let mut chars = trimmed.chars();
    let Some(first) = chars.next() else {
        return Err(RewriteError::InvalidEdition {
            edition: edition.to_owned(),
            reason: "edition must not be empty".to_owned(),
        });
    };
    if !first.is_ascii_digit() {
        return Err(RewriteError::InvalidEdition {
            edition: edition.to_owned(),
            reason: "edition must start with an ASCII digit".to_owned(),
        });
    }
    if !chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '.') {
        return Err(RewriteError::InvalidEdition {
            edition: edition.to_owned(),
            reason: "edition contains unsupported characters".to_owned(),
        });
    }
    Ok(trimmed)
}

fn validate_target(body: &str, code: &str) -> Result<(String, String), RewriteError> {
    let b = body.trim();
    let c = code.trim();
    if b.is_empty() || c.is_empty() {
        return Err(RewriteError::InvalidNormTarget {
            body: body.to_owned(),
            code: code.to_owned(),
        });
    }
    Ok((b.to_owned(), c.to_owned()))
}

fn insert_edit_for_norm_str(
    raw_token: &str,
    token_span: Span,
    target_body: &str,
    target_code: &str,
    edition: &str,
) -> Option<TextEdit> {
    let (prefix_len, inner) = if let Some(s) = raw_token.strip_prefix("r\"") {
        (2_u32, s.strip_suffix('"')?)
    } else {
        let s = raw_token.strip_prefix('"')?.strip_suffix('"')?;
        if s.contains('\\') {
            return None;
        }
        (1_u32, s)
    };
    let norm = parse_norm_ref(inner).ok()?;
    if norm.edition.is_some() {
        return None;
    }
    if !norm.body.eq_ignore_ascii_case(target_body)
        || !norm.code.eq_ignore_ascii_case(target_code)
    {
        return None;
    }
    let doc_region = match inner.split_once('#') {
        Some((doc, _clause)) => doc,
        None => inner,
    };
    let doc_end = doc_region.trim_end().len();
    let doc_offset = u32::try_from(doc_end).ok()?;
    let insert_at = token_span.start.checked_add(prefix_len)?.checked_add(doc_offset)?;
    Some(TextEdit::new(
        Span::new(insert_at, insert_at),
        format!(":{edition}"),
    ))
}

fn collect_origin_edits(
    node: &RedNode,
    target_body: &str,
    target_code: &str,
    edition: &str,
    edits: &mut Vec<TextEdit>,
) {
    if node.kind() == SyntaxKind::Origin {
        let mut saw_per = false;
        let mut in_list = false;
        for child in node.children() {
            if let RedElement::Token(tok) = child {
                let tk = tok.token.kind();
                if tok.token.is_trivia() {
                    continue;
                }
                if !saw_per {
                    if tk == TokenKind::Per {
                        saw_per = true;
                        continue;
                    }
                    break;
                }
                if in_list {
                    match tk {
                        TokenKind::Str | TokenKind::RawString => {
                            if let Some(edit) = insert_edit_for_norm_str(
                                tok.token.text(),
                                tok.span,
                                target_body,
                                target_code,
                                edition,
                            ) {
                                edits.push(edit);
                            }
                            continue;
                        }
                        TokenKind::Comma => continue,
                        TokenKind::RBracket => break,
                        _ => break,
                    }
                }
                if tk == TokenKind::LBracket {
                    in_list = true;
                    continue;
                }
                if matches!(tk, TokenKind::Str | TokenKind::RawString)
                    && let Some(edit) = insert_edit_for_norm_str(
                        tok.token.text(),
                        tok.span,
                        target_body,
                        target_code,
                        edition,
                    )
                {
                    edits.push(edit);
                }
                break;
            }
            break;
        }
    }

    for child in node.children() {
        if let RedElement::Node(child_node) = child {
            collect_origin_edits(&child_node, target_body, target_code, edition, edits);
        }
    }
}

pub fn pin_norm_edition(
    source: &str,
    body: &str,
    code: &str,
    edition: &str,
) -> Result<RewriteOutput, RewriteError> {
    let (target_body, target_code) = validate_target(body, code)?;
    let valid_edition = validate_edition(edition)?;
    let parsed = parse(source);
    let root = parsed.green.red();
    let mut edits = Vec::new();
    collect_origin_edits(&root, &target_body, &target_code, valid_edition, &mut edits);
    finalize_rewrite(source, &parsed, &edits)
}
