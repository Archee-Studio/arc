use crate::front::provenance::parse_norm_ref;
use crate::front::syntax::{
    Expr, Origin, OriginKind, OriginTarget, Span as SyntaxSpan, TokenKind, lex,
};
use arc_sys::io::Fix;

use crate::front::lint::rule::LintRuleId;
use crate::front::lint::walk::LintCtx;

fn origin_string_spans(source: &str, origin_span: SyntaxSpan, in_brackets: bool) -> Vec<SyntaxSpan> {
    let slice = origin_span.slice(source);
    let mut out = Vec::new();
    let mut inside = !in_brackets;
    for tok in lex(slice) {
        if tok.kind == TokenKind::Eof {
            break;
        }
        if tok.kind.is_trivia() {
            continue;
        }
        if in_brackets {
            if tok.kind == TokenKind::LBracket {
                inside = true;
                continue;
            }
            if tok.kind == TokenKind::RBracket && inside {
                break;
            }
        }
        if !inside {
            continue;
        }
        if matches!(tok.kind, TokenKind::Str | TokenKind::RawString) {
            out.push(SyntaxSpan::new(
                origin_span.start.saturating_add(tok.span.start),
                origin_span.start.saturating_add(tok.span.end),
            ));
            if !in_brackets {
                break;
            }
        } else if !in_brackets && matches!(tok.kind, TokenKind::At | TokenKind::LParen) {
            break;
        }
    }
    out
}

impl<'a> LintCtx<'a> {
    pub(crate) fn check_origin(&mut self, origin: &Origin) {
        match origin.kind {
            OriginKind::Assumed => {
                self.emit(
                    LintRuleId::UnsettledAssumption,
                    origin.span,
                    "unsettled `assumed` provenance must be replaced with `measured`, `given`, or `per` before release".to_owned(),
                    None,
                );
            }
            OriginKind::Per => match &origin.target {
                OriginTarget::Text(text) => {
                    let spans = origin_string_spans(self.source, origin.span, false);
                    let target_span = spans.first().copied().unwrap_or(origin.span);
                    let wrap_per = spans.is_empty();
                    self.check_norm_text(text, target_span, wrap_per);
                }
                OriginTarget::MultiText(items) => {
                    let spans = origin_string_spans(self.source, origin.span, true);
                    for (idx, text) in items.iter().enumerate() {
                        let target_span = spans.get(idx).copied().unwrap_or(origin.span);
                        self.check_norm_text(text, target_span, false);
                    }
                }
                OriginTarget::Expr(_) => {}
            },
            OriginKind::Given | OriginKind::Measured => {}
        }

        if let OriginTarget::Expr(expr) = &origin.target {
            self.visit_expr(expr);
        }
        if let Some(digest) = &origin.digest {
            self.visit_expr(digest);
        }
        for field in &origin.meta {
            self.visit_expr(&field.value);
        }
    }

    pub(crate) fn check_norm_text(&mut self, text: &str, span: SyntaxSpan, wrap_per: bool) {
        let prefix = if wrap_per { "per " } else { "" };
        match parse_norm_ref(text) {
            Ok(norm) if !norm.is_dated() => {
                let clause_suffix = match norm.clause {
                    Some(c) => format!("#{c}"),
                    None => String::new(),
                };
                let replacement =
                    format!("{prefix}\"{} {}:<YYYY>{clause_suffix}\"", norm.body, norm.code);
                let fix = Fix::new(
                    self.diag_span(span),
                    replacement,
                    "add an explicit edition year to the normative citation",
                );
                self.emit(
                    LintRuleId::UndatedNormCitation,
                    span,
                    format!("normative citation `{text}` is missing an edition year"),
                    Some(fix),
                );
            }
            Ok(norm) => {
                if let Some(edition) = &norm.edition {
                    let key = norm.family_key();
                    if let Some((first_body, first_code, first_ed)) = self.seen_editions.get(&key) {
                        if first_ed != edition {
                            let clause_suffix = match &norm.clause {
                                Some(c) => format!("#{c}"),
                                None => String::new(),
                            };
                            let replacement = format!(
                                "{prefix}\"{first_body} {first_code}:{first_ed}{clause_suffix}\""
                            );
                            let fix = Fix::new(
                                self.diag_span(span),
                                replacement,
                                "align normative citation edition with the first edition used in this file",
                            );
                            self.emit(
                                LintRuleId::UndatedNormCitation,
                                span,
                                format!(
                                    "normative citation `{} {}:{edition}` conflicts with earlier edition `{first_ed}`",
                                    norm.body, norm.code
                                ),
                                Some(fix),
                            );
                        }
                    } else {
                        self.seen_editions
                            .insert(key, (norm.body, norm.code, edition.clone()));
                    }
                }
            }
            Err(err) => {
                let fix = Fix::new(
                    self.diag_span(span),
                    format!("{prefix}\"ISO 286-2:2010#Table-1\""),
                    "use a dated normative citation (`<BODY> <CODE>:<EDITION>#<CLAUSE>`)",
                );
                self.emit(
                    LintRuleId::UndatedNormCitation,
                    span,
                    format!("invalid normative citation `{text}`: {err}"),
                    Some(fix),
                );
            }
        }
    }

    pub(crate) fn check_empty_invariant_expr(
        &mut self,
        expr: &Expr,
        span: SyntaxSpan,
        label: &str,
    ) {
        if crate::front::lint::expr_refs::is_empty_block(expr) {
            let fix = Fix::new(
                self.diag_span(expr.span()),
                "{ true }",
                "add a boolean constraint expression inside the block",
            );
            self.emit(
                LintRuleId::EmptyInvariantBlock,
                span,
                format!("empty {label} block enforces no constraint"),
                Some(fix),
            );
        }
    }
}
