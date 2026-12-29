use crate::front::syntax::ast::{Expr, FitSpec, Path, UnaryOp};
use crate::front::syntax::green::SyntaxKind;
use crate::front::syntax::parser::ty::is_known_si_unit;
use crate::front::syntax::parser::Parser;
use crate::front::syntax::token::TokenKind;

impl Parser<'_> {
    pub(crate) fn parse_postfix(&mut self, cp: usize, mut expr: Expr, allow_struct: bool) -> Expr {
        loop {
            match self.peek_kind() {
                TokenKind::Dot if !self.has_newline_before_next() => {
                    let _ = self.bump();
                    let (name, nsp) = self.expect_ident().unwrap_or_default();
                    let sp = expr.span().join(nsp);
                    if allow_struct
                        && self.at(TokenKind::LBrace)
                        && let Some(path) = expr_to_path(&expr, &name, nsp)
                    {
                        expr = self.parse_struct_lit(path);
                        continue;
                    }
                    self.green.start_node_at(cp, SyntaxKind::FieldExpr);
                    expr = Expr::Field {
                        target: Box::new(expr),
                        name,
                        span: sp,
                    };
                }
                TokenKind::Hash if !self.has_newline_before_next() => {
                    let _ = self.bump();
                    let (anchor, asp) = self
                        .expect_ident()
                        .unwrap_or_else(|| (String::new(), expr.span()));
                    let sp = expr.span().join(asp);
                    self.green.start_node_at(cp, SyntaxKind::AnchorExpr);
                    expr = Expr::Anchor {
                        target: Box::new(expr),
                        anchor,
                        span: sp,
                    };
                }
                TokenKind::LParen
                    if !self.has_newline_before_next()
                        && matches!(
                            expr,
                            Expr::Quantity { .. } | Expr::Int { .. } | Expr::Float { .. }
                        )
                        && self.is_asym_tolerance_ahead() =>
                {
                    expr = self.parse_asym_tolerance(cp, expr);
                }
                TokenKind::LParen if !self.has_newline_before_next() => {
                    let _ = self.bump();
                    let mut args = Vec::new();
                    let mut arg_names = Vec::new();
                    while !self.at(TokenKind::RParen) && !self.at(TokenKind::Eof) {
                        let arg_name = if self.at(TokenKind::Ident)
                            && self.peek_nth_kind(1) == TokenKind::Colon
                        {
                            let (name, _) = self.expect_ident().unwrap_or_default();
                            let _ = self.bump();
                            Some(name)
                        } else {
                            None
                        };
                        arg_names.push(arg_name);
                        args.push(self.parse_expr(true));
                        if !self.eat_list_sep() {
                            break;
                        }
                    }
                    let end = self
                        .expect(TokenKind::RParen)
                        .map_or(expr.span(), |t| t.span);
                    let sp = expr.span().join(end);
                    self.green.start_node_at(cp, SyntaxKind::CallExpr);
                    expr = Expr::Call {
                        callee: Box::new(expr),
                        args,
                        arg_names,
                        span: sp,
                    };
                }
                TokenKind::LBracket if !self.has_newline_before_next() => {
                    let _ = self.bump();
                    let index = self.parse_expr(true);
                    let end = self
                        .expect(TokenKind::RBracket)
                        .map_or(index.span(), |t| t.span);
                    let sp = expr.span().join(end);
                    self.green.start_node_at(cp, SyntaxKind::IndexExpr);
                    expr = Expr::Index {
                        target: Box::new(expr),
                        index: Box::new(index),
                        span: sp,
                    };
                }
                TokenKind::At if !self.has_newline_before_next() => {
                    let _ = self.bump();
                    let (hole, h_sp) = self
                        .expect_ident()
                        .unwrap_or_else(|| (String::new(), expr.span()));
                    let mut end = h_sp;
                    let shaft = if self.at(TokenKind::Slash)
                        && !self.has_newline_before_next()
                        && self.peek_nth_kind(1) == TokenKind::Ident
                    {
                        let _ = self.bump();
                        let (s, s_sp) = self
                            .expect_ident()
                            .unwrap_or_else(|| (String::new(), h_sp));
                        end = s_sp;
                        s
                    } else {
                        String::new()
                    };
                    let sp = expr.span().join(end);
                    self.green.start_node_at(cp, SyntaxKind::FitExpr);
                    expr = Expr::Fit {
                        value: Box::new(expr),
                        fit: FitSpec {
                            hole,
                            shaft,
                            span: h_sp.join(end),
                        },
                        span: sp,
                    };
                }
                TokenKind::Ident
                    if matches!(expr, Expr::List { .. })
                        && !self.has_newline_before_next()
                        && is_known_si_unit(self.text(self.peek_token().span)) =>
                {
                    let unit = self.parse_unit_expr();
                    let sp = expr.span().join(unit.span);
                    self.green.start_node_at(cp, SyntaxKind::FactoredUnitExpr);
                    expr = Expr::FactoredUnit {
                        expr: Box::new(expr),
                        unit,
                        span: sp,
                    };
                }
                TokenKind::LBrace if allow_struct && expr_is_path(&expr) => {
                    if let Some(path) = expr_to_exact_path(&expr) {
                        expr = self.parse_struct_lit(path);
                    } else {
                        break;
                    }
                }
                _ => break,
            }
        }
        expr
    }

    fn is_asym_tolerance_ahead(&self) -> bool {
        if !self.at(TokenKind::LParen) {
            return false;
        }
        if !matches!(self.peek_nth_kind(1), TokenKind::Plus | TokenKind::Minus) {
            return false;
        }
        if !matches!(self.peek_nth_kind(2), TokenKind::Int | TokenKind::Float) {
            return false;
        }
        let mut k: usize = 3;
        let mut saw_slash = false;
        while k < 32 {
            match self.peek_nth_kind(k) {
                TokenKind::Slash if !saw_slash => {
                    saw_slash = true;
                    if !matches!(
                        self.peek_nth_kind(k.saturating_add(1)),
                        TokenKind::Plus | TokenKind::Minus
                    ) {
                        return false;
                    }
                    if !matches!(
                        self.peek_nth_kind(k.saturating_add(2)),
                        TokenKind::Int | TokenKind::Float
                    ) {
                        return false;
                    }
                    k = k.saturating_add(3);
                }
                TokenKind::RParen => return saw_slash,
                TokenKind::Comma | TokenKind::Eof | TokenKind::Semi => return false,
                _ => k = k.saturating_add(1),
            }
        }
        false
    }

    fn parse_asym_tolerance(&mut self, cp: usize, base: Expr) -> Expr {
        let _ = self.bump();
        let upper = self.parse_signed_tol_bound();
        let _ = self.expect(TokenKind::Slash);
        let lower = self.parse_signed_tol_bound();
        let end = self
            .expect(TokenKind::RParen)
            .map_or(lower.span(), |t| t.span);
        let sp = base.span().join(end);
        self.green.start_node_at(cp, SyntaxKind::AsymToleranceExpr);
        Expr::AsymTolerance {
            base: Box::new(base),
            upper: Box::new(upper),
            lower: Box::new(lower),
            span: sp,
        }
    }

    fn parse_signed_tol_bound(&mut self) -> Expr {
        if let Some(minus) = self.eat(TokenKind::Minus) {
            let num = self.parse_number_or_quantity();
            let sp = minus.span.join(num.span());
            Expr::Unary {
                op: UnaryOp::Neg,
                expr: Box::new(num),
                span: sp,
            }
        } else {
            let _ = self.eat(TokenKind::Plus);
            self.parse_number_or_quantity()
        }
    }
}

fn expr_is_path(expr: &Expr) -> bool {
    match expr {
        Expr::Ident { .. } => true,
        Expr::Field { target, .. } => expr_is_path(target),
        _ => false,
    }
}

fn expr_to_exact_path(expr: &Expr) -> Option<Path> {
    let mut segs = Vec::new();
    let mut cur = expr;
    let end = expr.span();
    let start;
    loop {
        match cur {
            Expr::Ident { name, span } => {
                segs.push(name.clone());
                start = *span;
                break;
            }
            Expr::Field { target, name, .. } => {
                segs.push(name.clone());
                cur = target;
            }
            _ => return None,
        }
    }
    segs.reverse();
    Some(Path {
        segments: segs,
        span: start.join(end),
    })
}

fn expr_to_path(prefix: &Expr, last: &str, last_span: crate::front::syntax::span::Span) -> Option<Path> {
    let mut path = expr_to_exact_path(prefix)?;
    path.segments.push(last.to_owned());
    path.span = path.span.join(last_span);
    Some(path)
}
