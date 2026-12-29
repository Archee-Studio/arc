use crate::front::syntax::ast::{TypeExpr, UnitExp, UnitExpr, UnitFactor, UnitOp};
use crate::front::syntax::green::SyntaxKind;
use crate::front::syntax::parser::Parser;
use crate::front::syntax::token::TokenKind;

pub(crate) fn is_known_si_unit(sym: &str) -> bool {
    matches!(
        sym,
        "m" | "mm"
            | "cm"
            | "km"
            | "um"
            | "nm"
            | "ft"
            | "s"
            | "s2"
            | "ms"
            | "us"
            | "ns"
            | "min"
            | "h"
            | "kg"
            | "g"
            | "mg"
            | "t"
            | "lbm"
            | "N"
            | "kN"
            | "MN"
            | "lbf"
            | "Pa"
            | "kPa"
            | "MPa"
            | "GPa"
            | "bar"
            | "mbar"
            | "atm"
            | "K"
            | "dK"
            | "dC"
            | "dF"
            | "degC"
            | "degF"
            | "A"
            | "mA"
            | "uA"
            | "nA"
            | "kA"
            | "V"
            | "mV"
            | "uV"
            | "kV"
            | "W"
            | "mW"
            | "kW"
            | "MW"
            | "GW"
            | "J"
            | "kJ"
            | "MJ"
            | "Hz"
            | "kHz"
            | "MHz"
            | "GHz"
            | "Ohm"
            | "kOhm"
            | "MOhm"
            | "ohm"
            | "F"
            | "mF"
            | "uF"
            | "nF"
            | "pF"
            | "H"
            | "mH"
            | "uH"
            | "nH"
            | "C"
            | "T"
            | "mT"
            | "Wb"
            | "rad"
            | "deg"
            | "sr"
            | "rev"
            | "rpm"
            | "RPM"
            | "mol"
            | "cd"
            | "lm"
            | "lx"
            | "Nm"
            | "kNm"
            | "m2"
            | "m3"
            | "m4"
            | "mm2"
            | "mm3"
            | "mm4"
            | "cm2"
            | "cm3"
            | "L"
            | "mL"
            | "dB"
            | "pct"
            | "psi"
            | "ksi"
    )
}

impl Parser<'_> {
    pub(crate) fn parse_type_expr(&mut self) -> TypeExpr {
        self.start_node(SyntaxKind::TypeExpr);
        let result = match self.peek_kind() {
            TokenKind::Part => self.parse_part_type(),
            TokenKind::Fn => self.parse_fn_type(),
            TokenKind::LParen => self.parse_tuple_or_unit_type(),
            TokenKind::Ident => self.parse_path_type(),
            _ => {
                let sp = self.bump_error_node("expected type expression");
                TypeExpr::Error { span: sp }
            }
        };
        self.green.finish_node();
        result
    }

    fn parse_path_type(&mut self) -> TypeExpr {
        let path = self.parse_path();
        let mut end = path.span;
        let mut args = Vec::new();
        if self.at(TokenKind::Lt) {
            let _ = self.bump();
            while !self.at(TokenKind::Gt) && !self.at(TokenKind::Eof) {
                args.push(self.parse_type_expr());
                if !self.eat_list_sep() {
                    break;
                }
            }
            if let Some(gt) = self.expect(TokenKind::Gt) {
                end = gt.span;
            }
        }
        TypeExpr::Path {
            span: path.span.join(end),
            path,
            args,
        }
    }

    fn parse_part_type(&mut self) -> TypeExpr {
        let kw = self.bump();
        let mut end = kw.span;
        let mut params = Vec::new();
        let mut param_names = Vec::new();
        if self.expect(TokenKind::LParen).is_some() {
            while !self.at(TokenKind::RParen) && !self.at(TokenKind::Eof) {
                if self.at(TokenKind::Ident) && self.peek_nth_kind(1) == TokenKind::Colon {
                    let (name, _) = self.expect_ident().unwrap_or_default();
                    let _ = self.bump();
                    let ty = self.parse_type_expr();
                    param_names.push(Some(name));
                    params.push(ty);
                } else {
                    let ty = self.parse_type_expr();
                    param_names.push(None);
                    params.push(ty);
                }
                if !self.eat_list_sep() {
                    break;
                }
            }
            if let Some(rp) = self.expect(TokenKind::RParen) {
                end = rp.span;
            }
        }
        let ret = if self.eat(TokenKind::Arrow).is_some() {
            let r = self.parse_type_expr();
            end = r.span();
            Some(Box::new(r))
        } else {
            None
        };
        TypeExpr::Part {
            params,
            param_names,
            ret,
            span: kw.span.join(end),
        }
    }

    fn parse_fn_type(&mut self) -> TypeExpr {
        let kw = self.bump();
        let mut end = kw.span;
        let mut params = Vec::new();
        if self.expect(TokenKind::LParen).is_some() {
            while !self.at(TokenKind::RParen) && !self.at(TokenKind::Eof) {
                if self.at(TokenKind::Ident) && self.peek_nth_kind(1) == TokenKind::Colon {
                    let _ = self.bump();
                    let _ = self.bump();
                }
                params.push(self.parse_type_expr());
                if !self.eat_list_sep() {
                    break;
                }
            }
            if let Some(rp) = self.expect(TokenKind::RParen) {
                end = rp.span;
            }
        }
        let ret = if self.eat(TokenKind::Arrow).is_some() {
            let r = self.parse_type_expr();
            end = r.span();
            Some(Box::new(r))
        } else {
            None
        };
        TypeExpr::Fn {
            params,
            ret,
            span: kw.span.join(end),
        }
    }

    fn parse_tuple_or_unit_type(&mut self) -> TypeExpr {
        let lp = self.bump();
        if let Some(rp) = self.eat(TokenKind::RParen) {
            return TypeExpr::Unit {
                span: lp.span.join(rp.span),
            };
        }
        let mut items = Vec::new();
        items.push(self.parse_type_expr());
        while self.eat(TokenKind::Comma).is_some() {
            if self.at(TokenKind::RParen) {
                break;
            }
            items.push(self.parse_type_expr());
        }
        let end = self
            .expect(TokenKind::RParen)
            .map_or(lp.span, |tok| tok.span);
        if items.len() == 1 {
            return match items.pop() {
                Some(single) => single,
                None => TypeExpr::Unit {
                    span: lp.span.join(end),
                },
            };
        }
        TypeExpr::Tuple {
            items,
            span: lp.span.join(end),
        }
    }

    pub(crate) fn parse_unit_expr(&mut self) -> UnitExpr {
        self.start_node(SyntaxKind::UnitExpr);
        let mut factors = Vec::new();
        let first = self.parse_unit_factor(None);
        let start = first.span;
        let mut end = first.span;
        factors.push(first);

        while !self.has_newline_before_next() {
            let op = match self.peek_kind() {
                TokenKind::Slash if self.is_unit_continuation() => UnitOp::Div,
                TokenKind::Star if self.is_unit_continuation() => UnitOp::Mul,
                _ => break,
            };
            let _ = self.bump();
            let factor = self.parse_unit_factor(Some(op));
            end = factor.span;
            factors.push(factor);
        }

        self.green.finish_node();
        UnitExpr {
            factors,
            span: start.join(end),
        }
    }

    fn is_unit_continuation(&self) -> bool {
        if self.peek_nth_kind(1) != TokenKind::Ident {
            return false;
        }
        let tok1 = self.peek_nth_token(1);
        let tok2 = self.peek_nth_token(2);
        if matches!(tok2.kind, TokenKind::LParen | TokenKind::Dot) {
            let start = usize::try_from(tok1.span.end).unwrap_or(self.source.len());
            let end = usize::try_from(tok2.span.start).unwrap_or(self.source.len());
            let between = self.source.get(start..end).unwrap_or("");
            if !between.contains('\n') {
                return false;
            }
        }
        let sym = self.text(tok1.span);
        is_known_si_unit(sym)
    }

    fn parse_unit_factor(&mut self, op: Option<UnitOp>) -> UnitFactor {
        let tok = self.bump();
        let symbol = self.text(tok.span).to_owned();
        let mut end = tok.span;
        let exp = if self.eat(TokenKind::Caret).is_some() {
            let (parsed, exp_end) = self.parse_unit_exp();
            end = exp_end;
            parsed
        } else {
            None
        };
        UnitFactor {
            op,
            symbol,
            exp,
            span: tok.span.join(end),
        }
    }

    fn parse_unit_exp(&mut self) -> (Option<UnitExp>, crate::front::syntax::span::Span) {
        if self.eat(TokenKind::LParen).is_some() {
            let num = self.parse_signed_i32();
            let result = if self.eat(TokenKind::Slash).is_some() {
                let den = self.parse_signed_i32();
                match (num, den) {
                    (Some((n, _)), Some((d, _))) => Some(UnitExp::Frac(n, d)),
                    _ => None,
                }
            } else {
                num.map(|(n, _)| UnitExp::Int(n))
            };
            let end = self
                .expect(TokenKind::RParen)
                .map_or_else(|| self.peek_token().span, |t| t.span);
            (result, end)
        } else if let Some((n, sp)) = self.parse_signed_i32() {
            (Some(UnitExp::Int(n)), sp)
        } else {
            let sp = self.bump_error_node("expected unit exponent");
            (None, sp)
        }
    }

    fn parse_signed_i32(&mut self) -> Option<(i32, crate::front::syntax::span::Span)> {
        let neg = if self.at(TokenKind::Minus) && self.peek_nth_kind(1) == TokenKind::Int {
            self.eat(TokenKind::Minus)
        } else {
            None
        };
        if !self.at(TokenKind::Int) {
            return None;
        }
        let tok = self.bump();
        let raw = self.text(tok.span).replace('_', "");
        let parsed = raw.parse::<i32>().ok()?;
        let val = if neg.is_some() {
            parsed.checked_neg()?
        } else {
            parsed
        };
        let sp = neg.map_or(tok.span, |m| m.span.join(tok.span));
        Some((val, sp))
    }
}
