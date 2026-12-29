use crate::provenance::parse_norm_ref;
use crate::syntax::{TokenKind, lex};

use crate::lint::fix::error::RewriteError;

fn unquote_simple(raw: &str) -> Option<String> {
    let inner = raw.strip_prefix('"')?.strip_suffix('"')?;
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next()? {
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                other => {
                    out.push('\\');
                    out.push(other);
                }
            }
        } else {
            out.push(ch);
        }
    }
    Some(out)
}

pub(crate) fn validate_binding_name(name: &str) -> Result<(), RewriteError> {
    let tokens = lex(name);
    let mut non_trivia = tokens
        .iter()
        .filter(|tok| !tok.kind.is_trivia() && tok.kind != TokenKind::Eof);
    let Some(first) = non_trivia.next() else {
        return Err(RewriteError::InvalidIdentifier {
            name: name.to_owned(),
            reason: "binding name must not be empty".to_owned(),
        });
    };
    if first.kind != TokenKind::Ident || non_trivia.next().is_some() {
        return Err(RewriteError::InvalidIdentifier {
            name: name.to_owned(),
            reason: "binding name must be a single identifier".to_owned(),
        });
    }
    Ok(())
}

fn validate_per_str(raw: &str, origin: &str) -> Result<(), RewriteError> {
    let text = unquote_simple(raw).ok_or_else(|| RewriteError::InvalidOrigin {
        origin: origin.to_owned(),
        reason: "invalid quoted normative citation".to_owned(),
    })?;
    parse_norm_ref(&text).map_err(|err| RewriteError::InvalidOrigin {
        origin: origin.to_owned(),
        reason: err.to_string(),
    })?;
    Ok(())
}

pub(crate) fn validate_settled_origin(origin: &str) -> Result<String, RewriteError> {
    let trimmed = origin.trim();
    if trimmed.is_empty() {
        return Err(RewriteError::InvalidOrigin {
            origin: origin.to_owned(),
            reason: "origin must not be empty".to_owned(),
        });
    }
    let tokens = lex(trimmed);
    let non_trivia: Vec<_> = tokens
        .iter()
        .filter(|tok| !tok.kind.is_trivia() && tok.kind != TokenKind::Eof)
        .collect();
    let Some(kw) = non_trivia.first() else {
        return Err(RewriteError::InvalidOrigin {
            origin: origin.to_owned(),
            reason: "missing origin keyword".to_owned(),
        });
    };
    let Some(second) = non_trivia.get(1) else {
        return Err(RewriteError::InvalidOrigin {
            origin: origin.to_owned(),
            reason: "expected string literal after origin keyword".to_owned(),
        });
    };
    if kw.kind == TokenKind::Per && second.kind == TokenKind::LBracket {
        let Some(last) = non_trivia.last() else {
            return Err(RewriteError::InvalidOrigin {
                origin: origin.to_owned(),
                reason: "unclosed citation list".to_owned(),
            });
        };
        if last.kind != TokenKind::RBracket || non_trivia.len() < 4 {
            return Err(RewriteError::InvalidOrigin {
                origin: origin.to_owned(),
                reason: "settled multi-citation origin must be `per [\"...\", ...]`".to_owned(),
            });
        }
        let body = non_trivia
            .get(2..non_trivia.len().saturating_sub(1))
            .unwrap_or(&[]);
        let mut expect_str = true;
        for tok in body {
            if expect_str {
                if tok.kind != TokenKind::Str {
                    return Err(RewriteError::InvalidOrigin {
                        origin: origin.to_owned(),
                        reason: "expected string literal inside `per [...]`".to_owned(),
                    });
                }
                validate_per_str(tok.span.slice(trimmed), origin)?;
                expect_str = false;
            } else if tok.kind == TokenKind::Comma {
                expect_str = true;
            } else {
                return Err(RewriteError::InvalidOrigin {
                    origin: origin.to_owned(),
                    reason: "expected `,` between citations in `per [...]`".to_owned(),
                });
            }
        }
        if expect_str {
            return Err(RewriteError::InvalidOrigin {
                origin: origin.to_owned(),
                reason: "trailing comma or empty entry in `per [...]`".to_owned(),
            });
        }
        return Ok(trimmed.to_owned());
    }
    if kw.kind == TokenKind::Per
        && let [_, word, open, text, close] = non_trivia.as_slice()
        && word.kind == TokenKind::Ident
        && open.kind == TokenKind::LParen
        && text.kind == TokenKind::Str
        && close.kind == TokenKind::RParen
        && matches!(word.span.slice(trimmed), "given" | "measured")
    {
        return Ok(trimmed.to_owned());
    }
    if non_trivia.len() != 2 || second.kind != TokenKind::Str {
        return Err(RewriteError::InvalidOrigin {
            origin: origin.to_owned(),
            reason:
                "settled origin must be `per given(\"...\")`, `per measured(\"...\")`, `per \"...\"`, or `per [\"...\"]`"
                    .to_owned(),
        });
    }
    match kw.kind {
        TokenKind::Per => {
            validate_per_str(second.span.slice(trimmed), origin)?;
            Ok(trimmed.to_owned())
        }
        _ => Err(RewriteError::InvalidOrigin {
            origin: origin.to_owned(),
            reason: "settled origin must start with `per`".to_owned(),
        }),
    }
}
