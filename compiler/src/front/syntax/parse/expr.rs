use crate::front::syntax::ast::{BinaryOp, Expr, JoinKind, Path, Stmt, ToleranceSpec, UnaryOp};
use crate::front::syntax::green::SyntaxKind;
use crate::front::syntax::parser::{Parser, strip_raw_string, unescape_string};
use crate::front::syntax::span::Span;
use crate::front::syntax::token::TokenKind;

impl Parser<'_> {
    pub(crate) fn parse_expr(&mut self, allow_struct: bool) -> Expr {
        self.parse_expr_bp(0, allow_struct, true, true)
    }

    pub(crate) fn parse_expr_no_eq(&mut self) -> Expr {
        self.parse_expr_bp(0, true, false, true)
    }

    pub(crate) fn parse_join_expr(&mut self) -> Expr {
        let cp = self.checkpoint();
        let lhs = self.parse_prefix(false);
        self.parse_postfix(cp, lhs, false)
    }

    pub(crate) fn parse_block_expr(&mut self) -> Expr {
        self.start_node(SyntaxKind::Block);
        let start = self.peek_token().span;
        let mut end = start;
        let mut stmts = Vec::new();
        let mut tail = None;
        if self.expect(TokenKind::LBrace).is_some() {
            while !self.at(TokenKind::RBrace) && !self.at(TokenKind::Eof) {
                let before = self.pos;
                let stmt = self.parse_stmt();
                let had_semi = self.eat(TokenKind::Semi).is_some();
                if !had_semi && self.at(TokenKind::RBrace) {
                    if let Stmt::Expr { expr, .. } = stmt {
                        tail = Some(Box::new(expr));
                    } else {
                        stmts.push(stmt);
                    }
                } else {
                    stmts.push(stmt);
                }
                if self.pos == before {
                    let _ = self.bump_error_node("expected statement or expression");
                }
            }
            if let Some(rb) = self.expect(TokenKind::RBrace) {
                end = rb.span;
            }
        }
        self.green.finish_node();
        Expr::Block {
            stmts,
            tail,
            span: start.join(end),
        }
    }

    fn parse_expr_bp(
        &mut self,
        min_bp: u8,
        allow_struct: bool,
        allow_eq: bool,
        allow_in: bool,
    ) -> Expr {
        let cp = self.checkpoint();
        let mut lhs = self.parse_prefix(allow_struct);
        lhs = self.parse_postfix(cp, lhs, allow_struct);

        loop {
            let kind = self.peek_kind();
            if kind == TokenKind::EqEq && !allow_eq {
                break;
            }
            if kind == TokenKind::In && !allow_in {
                break;
            }
            if kind == TokenKind::PlusMinus && !self.has_newline_before_next() {
                let (l_bp, r_bp) = (75, 76);
                if l_bp < min_bp {
                    break;
                }
                let _ = self.bump();
                let delta = self.parse_expr_bp(r_bp, false, allow_eq, allow_in);
                let pct = self.eat(TokenKind::Percent);
                let is_percent = pct.is_some();
                let tol_span = pct.map_or(delta.span(), |t| delta.span().join(t.span));
                let sp = lhs.span().join(tol_span);
                self.green.start_node_at(cp, SyntaxKind::ToleranceExpr);
                lhs = Expr::Tolerance {
                    value: Box::new(lhs),
                    tol: ToleranceSpec {
                        delta: Box::new(delta),
                        is_percent,
                        span: tol_span,
                    },
                    span: sp,
                };
                continue;
            }
            if kind == TokenKind::As && !self.has_newline_before_next() {
                let l_bp: u8 = 55;
                if l_bp < min_bp {
                    break;
                }
                let _ = self.bump();
                let target_unit = self.parse_unit_expr();
                let sp = lhs.span().join(target_unit.span);
                self.green.start_node_at(cp, SyntaxKind::CastExpr);
                lhs = Expr::Cast {
                    expr: Box::new(lhs),
                    target_unit,
                    span: sp,
                };
                continue;
            }
            if kind == TokenKind::PipeArrow {
                let (l_bp, r_bp) = (10, 11);
                if l_bp < min_bp {
                    break;
                }
                let _ = self.bump();
                let rhs = self.parse_expr_bp(r_bp, allow_struct, allow_eq, allow_in);
                let sp = lhs.span().join(rhs.span());
                self.green.start_node_at(cp, SyntaxKind::PipeExpr);
                lhs = Expr::Pipe {
                    lhs: Box::new(lhs),
                    rhs: Box::new(rhs),
                    span: sp,
                };
                continue;
            }
            if self.at_contextual("on")
                && !self.has_newline_before_next()
                && !self.has_newline_after_next()
                && !matches!(
                    self.peek_nth_kind(1),
                    TokenKind::Comma
                        | TokenKind::RBrace
                        | TokenKind::LBrace
                        | TokenKind::Semi
                        | TokenKind::Eof
                )
            {
                let l_bp: u8 = 5;
                if l_bp < min_bp {
                    break;
                }
                let _ = self.bump();
                let host = self.parse_join_expr();
                let mut end = host.span();
                let options = if allow_struct {
                    let (opts, opt_end) = self.parse_join_options_opt(end);
                    end = opt_end;
                    opts
                } else {
                    Vec::new()
                };
                let sp = lhs.span().join(end);
                self.green.start_node_at(cp, SyntaxKind::PlacedExpr);
                lhs = Expr::Placed {
                    value: Box::new(lhs),
                    kind: JoinKind::On,
                    hosts: vec![host],
                    options,
                    span: sp,
                };
                continue;
            }
            if allow_in
                && kind == TokenKind::In
                && !self.has_newline_before_next()
                && matches!(lhs, Expr::Call { .. } | Expr::StructLit { .. })
                && self.is_placed_in_ahead()
            {
                let l_bp: u8 = 5;
                if l_bp < min_bp {
                    break;
                }
                let _ = self.bump();
                let host = self.parse_join_expr();
                let mut end = host.span();
                let options = if allow_struct {
                    let (opts, opt_end) = self.parse_join_options_opt(end);
                    end = opt_end;
                    opts
                } else {
                    Vec::new()
                };
                let sp = lhs.span().join(end);
                self.green.start_node_at(cp, SyntaxKind::PlacedExpr);
                lhs = Expr::Placed {
                    value: Box::new(lhs),
                    kind: JoinKind::In,
                    hosts: vec![host],
                    options,
                    span: sp,
                };
                continue;
            }
            if matches!(kind, TokenKind::DotDot | TokenKind::DotDotEq)
                && !self.has_newline_before_next()
            {
                let (l_bp, r_bp) = (50, 51);
                if l_bp < min_bp {
                    break;
                }
                let inclusive = kind == TokenKind::DotDotEq;
                let _ = self.bump();
                let rhs = self.parse_expr_bp(r_bp, allow_struct, allow_eq, allow_in);
                let sp = lhs.span().join(rhs.span());
                if is_bare_number(&lhs)
                    && let Expr::Quantity {
                        raw,
                        is_float,
                        unit,
                        span: q_span,
                    } = rhs
                {
                    let num_len = u32::try_from(raw.len()).unwrap_or(0);
                    let end_sp = Span::new(q_span.start, q_span.start.saturating_add(num_len));
                    let bare_end = if is_float {
                        Expr::Float { raw, span: end_sp }
                    } else {
                        Expr::Int { raw, span: end_sp }
                    };
                    let range_span = lhs.span().join(end_sp);
                    self.green.start_node_at(cp, SyntaxKind::RangeExpr);
                    self.green.start_node_at(cp, SyntaxKind::FactoredUnitExpr);
                    lhs = Expr::FactoredUnit {
                        expr: Box::new(Expr::Range {
                            start: Box::new(lhs),
                            end: Box::new(bare_end),
                            inclusive,
                            span: range_span,
                        }),
                        unit,
                        span: sp,
                    };
                } else {
                    self.green.start_node_at(cp, SyntaxKind::RangeExpr);
                    lhs = Expr::Range {
                        start: Box::new(lhs),
                        end: Box::new(rhs),
                        inclusive,
                        span: sp,
                    };
                }
                continue;
            }
            let Some((op, l_bp, r_bp)) = infix_op(kind) else {
                break;
            };
            if l_bp < min_bp {
                break;
            }
            let _ = self.bump();
            let rhs = self.parse_expr_bp(r_bp, allow_struct, allow_eq, allow_in);
            let sp = lhs.span().join(rhs.span());
            self.green.start_node_at(cp, SyntaxKind::BinaryExpr);
            lhs = Expr::Binary {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
                span: sp,
            };
        }

        lhs
    }

    fn is_placed_in_ahead(&self) -> bool {
        if !matches!(self.peek_nth_kind(1), TokenKind::Ident | TokenKind::SelfKw) {
            return false;
        }
        let mut k: usize = 2;
        while k < 32 {
            match self.peek_nth_kind(k) {
                TokenKind::Dot | TokenKind::Hash => k = k.saturating_add(2),
                TokenKind::LBracket => {
                    let mut depth: usize = 1;
                    k = k.saturating_add(1);
                    while k < 32 && depth > 0 {
                        match self.peek_nth_kind(k) {
                            TokenKind::LBracket => depth = depth.saturating_add(1),
                            TokenKind::RBracket => depth = depth.saturating_sub(1),
                            TokenKind::Eof => return false,
                            _ => {}
                        }
                        k = k.saturating_add(1);
                    }
                }
                TokenKind::DotDot | TokenKind::DotDotEq => return false,
                _ => return true,
            }
        }
        true
    }

    pub(crate) fn parse_prefix(&mut self, allow_struct: bool) -> Expr {
        match self.peek_kind() {
            TokenKind::Int | TokenKind::Float => self.parse_number_or_quantity(),
            TokenKind::Str => {
                self.start_node(SyntaxKind::LiteralExpr);
                let tok = self.bump();
                let value = unescape_string(self.text(tok.span));
                self.green.finish_node();
                Expr::Str {
                    value,
                    span: tok.span,
                }
            }
            TokenKind::RawString => {
                self.start_node(SyntaxKind::LiteralExpr);
                let tok = self.bump();
                let value = strip_raw_string(self.text(tok.span)).to_owned();
                self.green.finish_node();
                Expr::RawStr {
                    value,
                    span: tok.span,
                }
            }
            TokenKind::True => {
                self.start_node(SyntaxKind::LiteralExpr);
                let tok = self.bump();
                self.green.finish_node();
                Expr::Bool {
                    value: true,
                    span: tok.span,
                }
            }
            TokenKind::False => {
                self.start_node(SyntaxKind::LiteralExpr);
                let tok = self.bump();
                self.green.finish_node();
                Expr::Bool {
                    value: false,
                    span: tok.span,
                }
            }
            TokenKind::SelfKw => {
                self.start_node(SyntaxKind::LiteralExpr);
                let tok = self.bump();
                self.green.finish_node();
                Expr::SelfRef { span: tok.span }
            }
            TokenKind::Ident => {
                let tok = self.bump();
                let name = self.text(tok.span).to_owned();
                if allow_struct && self.at(TokenKind::LBrace) {
                    let path = Path {
                        segments: vec![name],
                        span: tok.span,
                    };
                    self.parse_struct_lit(path)
                } else {
                    Expr::Ident {
                        name,
                        span: tok.span,
                    }
                }
            }
            TokenKind::Dot if self.peek_nth_kind(1) == TokenKind::Ident => {
                let dot = self.bump();
                let ident = self.bump();
                Expr::DotVariant {
                    name: self.text(ident.span).to_owned(),
                    span: dot.span.join(ident.span),
                }
            }
            TokenKind::Minus | TokenKind::Bang => {
                self.start_node(SyntaxKind::UnaryExpr);
                let tok = self.bump();
                let op = if tok.kind == TokenKind::Minus {
                    UnaryOp::Neg
                } else {
                    UnaryOp::Not
                };
                let expr = self.parse_expr_bp(80, allow_struct, true, true);
                let sp = tok.span.join(expr.span());
                self.green.finish_node();
                Expr::Unary {
                    op,
                    expr: Box::new(expr),
                    span: sp,
                }
            }
            TokenKind::LParen => self.parse_paren_or_tuple(),
            TokenKind::LBracket => self.parse_list_expr(),
            TokenKind::LBrace => self.parse_block_expr(),
            TokenKind::Provide => self.parse_provide_expr(),
            TokenKind::If => self.parse_if_expr(),
            TokenKind::Match => self.parse_match_expr(),
            TokenKind::For => self.parse_for_expr(),
            TokenKind::Forall | TokenKind::Exists => self.parse_quantifier_expr(),
            TokenKind::Pipe | TokenKind::OrOr => self.parse_lambda_expr(),
            _ => {
                let sp = self.bump_error_node("expected expression");
                Expr::Error { span: sp }
            }
        }
    }

    pub(crate) fn parse_number_or_quantity(&mut self) -> Expr {
        let tok = self.bump();
        let is_float = tok.kind == TokenKind::Float;
        let raw = self.text(tok.span).to_owned();
        if self.peek_kind() == TokenKind::Ident
            && !self.has_newline_before_next()
            && !is_clause_keyword(self.text(self.peek_token().span))
        {
            let unit = self.parse_unit_expr();
            let sp = tok.span.join(unit.span);
            Expr::Quantity {
                raw,
                is_float,
                unit,
                span: sp,
            }
        } else if is_float {
            Expr::Float {
                raw,
                span: tok.span,
            }
        } else {
            Expr::Int {
                raw,
                span: tok.span,
            }
        }
    }
}

fn is_bare_number(expr: &Expr) -> bool {
    match expr {
        Expr::Int { .. } | Expr::Float { .. } => true,
        Expr::Unary {
            op: UnaryOp::Neg,
            expr: inner,
            ..
        } => matches!(inner.as_ref(), Expr::Int { .. } | Expr::Float { .. }),
        _ => false,
    }
}

fn is_clause_keyword(sym: &str) -> bool {
    matches!(
        sym,
        "guess" | "within" | "step" | "on" | "decreases" | "expect_fail"
    )
}

fn infix_op(kind: TokenKind) -> Option<(BinaryOp, u8, u8)> {
    match kind {
        TokenKind::OrOr => Some((BinaryOp::Or, 20, 21)),
        TokenKind::AndAnd => Some((BinaryOp::And, 30, 31)),
        TokenKind::EqEq => Some((BinaryOp::Eq, 40, 41)),
        TokenKind::BangEq => Some((BinaryOp::Ne, 40, 41)),
        TokenKind::Lt => Some((BinaryOp::Lt, 40, 41)),
        TokenKind::LtEq => Some((BinaryOp::Le, 40, 41)),
        TokenKind::Gt => Some((BinaryOp::Gt, 40, 41)),
        TokenKind::GtEq => Some((BinaryOp::Ge, 40, 41)),
        TokenKind::In => Some((BinaryOp::In, 40, 41)),
        TokenKind::Plus => Some((BinaryOp::Add, 60, 61)),
        TokenKind::Minus => Some((BinaryOp::Sub, 60, 61)),
        TokenKind::Star => Some((BinaryOp::Mul, 70, 71)),
        TokenKind::Slash => Some((BinaryOp::Div, 70, 71)),
        TokenKind::Caret => Some((BinaryOp::Pow, 91, 90)),
        _ => None,
    }
}
