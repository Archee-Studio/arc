use std::collections::BTreeSet;

use crate::syntax::{
    BinaryOp, Contract, Expr, File, ItemKind, PartMember, Span, Stmt, UnaryOp, format_expr,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unsourced {
    pub owner: String,
    pub name: Option<String>,
    pub text: String,
    pub span: Span,
}

struct Bound<'a> {
    name: &'a str,
    value: &'a Expr,
    sourced: bool,
    span: Span,
}

#[derive(Default)]
struct Scope<'a> {
    bound: Vec<Bound<'a>>,
    required: Vec<(&'a Expr, bool)>,
}

#[must_use]
pub fn unsourced(file: &File) -> Vec<Unsourced> {
    let mut found = Vec::new();
    for item in &file.items {
        let mut scope = Scope::default();
        let owner = match &item.kind {
            ItemKind::Part(part) => {
                for param in &part.params {
                    if let Some(value) = &param.default {
                        scope.bind(&param.name, value, param.origin.is_some(), param.span);
                    }
                }
                scope.header(&part.contracts);
                for member in &part.members {
                    scope.member(member);
                }
                &part.name
            }
            ItemKind::Fn(function) => {
                for param in &function.params {
                    if let Some(value) = &param.default {
                        scope.bind(&param.name, value, param.origin.is_some(), param.span);
                    }
                }
                scope.header(&function.contracts);
                scope.expr(&function.body);
                &function.name
            }
            ItemKind::Test(test) => {
                for stmt in &test.body {
                    scope.stmt(stmt);
                }
                &test.name
            }
            _ => continue,
        };
        scope.gather(owner, &mut found);
    }
    found.sort_by_key(|one| one.span.start);
    found
}

impl<'a> Scope<'a> {
    fn bind(&mut self, name: &'a str, value: &'a Expr, sourced: bool, span: Span) {
        self.bound.push(Bound { name, value, sourced, span });
    }

    fn header(&mut self, rules: &'a [Contract]) {
        self.required.extend(rules.iter().map(|rule| (&rule.expr, rule.origin.is_some())));
    }

    fn member(&mut self, member: &'a PartMember) {
        match member {
            PartMember::Attributed { member, .. } => self.member(member),
            PartMember::Let { name, value, origin, span, .. }
            | PartMember::Assign { name, value, origin, span, .. } => {
                self.bind(name, value, origin.is_some(), *span);
                self.expr(value);
            }
            PartMember::Require { expr, origin, .. } => {
                self.required.push((expr, origin.is_some()));
            }
            PartMember::If { then_members, else_members, .. } => {
                for inner in then_members.iter().chain(else_members) {
                    self.member(inner);
                }
            }
            _ => {}
        }
    }

    fn stmt(&mut self, stmt: &'a Stmt) {
        match stmt {
            Stmt::Let { name, value, origin, span, .. } => {
                self.bind(name, value, origin.is_some(), *span);
                self.expr(value);
            }
            Stmt::Require { expr, origin, .. } => self.required.push((expr, origin.is_some())),
            Stmt::Expr { expr, .. } => self.expr(expr),
        }
    }

    fn expr(&mut self, expr: &'a Expr) {
        if let Expr::Block { stmts, tail, .. } = expr {
            for stmt in stmts {
                self.stmt(stmt);
            }
            if let Some(last) = tail {
                self.expr(last);
            }
        } else {
            expr.each_child(&mut |child| self.expr(child));
        }
    }

    fn gather(&self, owner: &str, found: &mut Vec<Unsourced>) {
        let mut names = BTreeSet::new();
        let mut waiting: Vec<&Expr> = Vec::new();
        for (expr, sourced) in &self.required {
            waiting.push(expr);
            if !sourced {
                limits(expr, owner, found);
            }
        }
        let mut seen = BTreeSet::new();
        while let Some(expr) = waiting.pop() {
            if let Expr::Ident { name, .. } = expr
                && names.insert(name.as_str())
            {
                for (at, bound) in self.bound.iter().enumerate() {
                    if bound.name != name || !seen.insert(at) || bound.sourced {
                        continue;
                    }
                    if is_number(bound.value) {
                        found.push(Unsourced {
                            owner: owner.to_owned(),
                            name: Some(bound.name.to_owned()),
                            text: format_expr(bound.value),
                            span: bound.span,
                        });
                    } else {
                        waiting.push(bound.value);
                    }
                }
            }
            if !matches!(expr, Expr::Origin { .. }) {
                expr.each_child(&mut |child| waiting.push(child));
            }
        }
    }
}

fn limits(expr: &Expr, owner: &str, found: &mut Vec<Unsourced>) {
    if let Expr::Binary { op, lhs, rhs, .. } = expr
        && matches!(op, BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge | BinaryOp::Eq | BinaryOp::Ne)
    {
        for side in [lhs, rhs] {
            if is_number(side) && !is_zero(side) {
                found.push(Unsourced {
                    owner: owner.to_owned(),
                    name: None,
                    text: format_expr(side),
                    span: side.span(),
                });
            }
        }
    }
    expr.each_child(&mut |child| limits(child, owner, found));
}

fn is_number(expr: &Expr) -> bool {
    match expr {
        Expr::Int { .. } | Expr::Float { .. } | Expr::Quantity { .. } => true,
        Expr::Unary { op: UnaryOp::Neg, expr: inner, .. }
        | Expr::Paren { inner, .. }
        | Expr::Tolerance { value: inner, .. }
        | Expr::AsymTolerance { base: inner, .. }
        | Expr::Fit { value: inner, .. } => is_number(inner),
        Expr::List { items, .. } | Expr::Tuple { items, .. } => {
            !items.is_empty() && items.iter().all(is_number)
        }
        _ => false,
    }
}

fn is_zero(expr: &Expr) -> bool {
    let text = format_expr(expr);
    let digits: String = text
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == '-')
        .collect();
    digits.parse::<f64>().is_ok_and(|value| value == 0.0)
}
