use crate::front::syntax::{
    Contract, Expr, Item, ItemKind, LayerBinding, Origin, OriginKind, OriginTarget, Param,
    PartMember, Stmt, TraitField, parse,
};

use crate::front::lint::fix::edit::TextEdit;
use crate::front::lint::fix::error::RewriteError;
use crate::front::lint::fix::output::{RewriteOutput, finalize_rewrite};
use crate::front::lint::fix::settle_validate::{validate_binding_name, validate_settled_origin};

struct Visitor<'a> {
    target: &'a str,
    replacement: &'a str,
    edits: Vec<TextEdit>,
}

impl Visitor<'_> {
    fn visit_origin_opt(&mut self, name: &str, origin: Option<&Origin>) {
        let Some(orig) = origin else {
            return;
        };
        if name == self.target && orig.kind == OriginKind::Assumed {
            self.edits.push(TextEdit::new(orig.span, self.replacement));
            return;
        }
        if let OriginTarget::Expr(expr) = &orig.target {
            self.visit_expr(expr);
        }
        if let Some(digest) = &orig.digest {
            self.visit_expr(digest);
        }
        for field in &orig.meta {
            self.visit_expr(&field.value);
        }
    }

    fn visit_params(&mut self, params: &[Param]) {
        for param in params {
            self.visit_origin_opt(&param.name, param.origin.as_ref());
            if let Some(default) = &param.default {
                self.visit_expr(default);
            }
        }
    }

    fn visit_contracts(&mut self, contracts: &[Contract]) {
        for contract in contracts {
            self.visit_expr(&contract.expr);
            self.visit_origin_opt("", contract.origin.as_ref());
        }
    }

    fn visit_expr_opt(&mut self, expr: Option<&Expr>) {
        if let Some(e) = expr {
            self.visit_expr(e);
        }
    }

    fn visit_expr(&mut self, expr: &Expr) {
        match expr {
            Expr::Block { stmts, tail, .. } => {
                for stmt in stmts {
                    self.visit_stmt(stmt);
                }
                self.visit_expr_opt(tail.as_deref());
            }
            Expr::Tolerance { value, tol, .. } => {
                self.visit_expr(value);
                self.visit_expr(&tol.delta);
            }
            Expr::AsymTolerance {
                base, upper, lower, ..
            } => {
                self.visit_expr(base);
                self.visit_expr(upper);
                self.visit_expr(lower);
            }
            Expr::Cast { expr: body, .. }
            | Expr::FactoredUnit { expr: body, .. }
            | Expr::Anchor { target: body, .. }
            | Expr::Provide { body, .. }
            | Expr::Unary { expr: body, .. }
            | Expr::Lambda { body, .. }
            | Expr::Paren { inner: body, .. }
            | Expr::Fit { value: body, .. }
            | Expr::Field { target: body, .. } => self.visit_expr(body),
            Expr::Origin {
                expr: body, origin, ..
            } => {
                self.visit_expr(body);
                self.visit_origin_opt("", Some(origin));
            }
            Expr::If {
                cond,
                then_branch,
                else_branch,
                ..
            } => {
                self.visit_expr(cond);
                self.visit_expr(then_branch);
                self.visit_expr_opt(else_branch.as_deref());
            }
            Expr::Match {
                scrutinee, arms, ..
            } => {
                self.visit_expr(scrutinee);
                for arm in arms {
                    self.visit_expr_opt(arm.guard.as_ref());
                    self.visit_expr(&arm.body);
                }
            }
            Expr::For {
                iter, filter, body, ..
            }
            | Expr::Quantifier {
                iter, filter, body, ..
            } => {
                self.visit_expr(iter);
                self.visit_expr_opt(filter.as_deref());
                self.visit_expr(body);
            }
            Expr::Binary { lhs, rhs, .. }
            | Expr::Pipe { lhs, rhs, .. }
            | Expr::Range {
                start: lhs,
                end: rhs,
                ..
            }
            | Expr::Index {
                target: lhs,
                index: rhs,
                ..
            } => {
                self.visit_expr(lhs);
                self.visit_expr(rhs);
            }
            Expr::Call { callee, args, .. } => {
                self.visit_expr(callee);
                for arg in args {
                    self.visit_expr(arg);
                }
            }
            Expr::StructLit { fields, spread, .. } => {
                for field in fields {
                    self.visit_expr_opt(field.value.as_ref());
                }
                self.visit_expr_opt(spread.as_deref());
            }
            Expr::List { items, .. } | Expr::Tuple { items, .. } => {
                for item in items {
                    self.visit_expr(item);
                }
            }
            Expr::Placed {
                value,
                hosts,
                options,
                ..
            } => {
                self.visit_expr(value);
                for h in hosts {
                    self.visit_expr(h);
                }
                for opt in options {
                    self.visit_expr(&opt.value);
                }
            }
            Expr::Int { .. }
            | Expr::Float { .. }
            | Expr::Quantity { .. }
            | Expr::Bool { .. }
            | Expr::Str { .. }
            | Expr::RawStr { .. }
            | Expr::Ident { .. }
            | Expr::SelfRef { .. }
            | Expr::DotVariant { .. }
            | Expr::Error { .. } => {}
        }
    }

    fn visit_stmt(&mut self, stmt: &Stmt) {
        match stmt {
            Stmt::Let {
                name,
                value,
                origin,
                ..
            } => {
                self.visit_origin_opt(name, origin.as_ref());
                self.visit_expr(value);
            }
            Stmt::Eq {
                lhs, rhs, within, ..
            } => {
                self.visit_expr(lhs);
                self.visit_expr(rhs);
                self.visit_expr_opt(within.as_ref());
            }
            Stmt::Invariant { expr, origin, .. } => {
                self.visit_expr(expr);
                self.visit_origin_opt("", origin.as_ref());
            }
            Stmt::Rel { expr, .. } | Stmt::Expr { expr, .. } => {
                self.visit_expr(expr);
            }
            Stmt::Solve { domain, guess, .. } => {
                self.visit_expr_opt(domain.as_ref());
                self.visit_expr_opt(guess.as_ref());
            }
            Stmt::Connect { from, targets, .. } => {
                self.visit_expr_opt(from.index.as_ref());
                for t in targets {
                    self.visit_expr_opt(t.index.as_ref());
                }
            }
        }
    }

    fn visit_member(&mut self, member: &PartMember) {
        match member {
            PartMember::Attributed {
                attrs,
                member: inner,
                ..
            } => {
                for attr in attrs {
                    for arg in &attr.args {
                        self.visit_expr(&arg.value);
                    }
                }
                self.visit_member(inner);
            }
            PartMember::Let {
                name,
                value,
                origin,
                ..
            }
            | PartMember::Assign {
                name,
                value,
                origin,
                ..
            } => {
                self.visit_origin_opt(name, origin.as_ref());
                self.visit_expr(value);
            }
            PartMember::Port { args, .. } => {
                for arg in args {
                    self.visit_expr(arg);
                }
            }
            PartMember::Solve { domain, guess, .. } => {
                self.visit_expr_opt(domain.as_ref());
                self.visit_expr_opt(guess.as_ref());
            }
            PartMember::Eq {
                lhs, rhs, within, ..
            } => {
                self.visit_expr(lhs);
                self.visit_expr(rhs);
                self.visit_expr_opt(within.as_ref());
            }
            PartMember::Invariant { expr, origin, .. } => {
                self.visit_expr(expr);
                self.visit_origin_opt("", origin.as_ref());
            }
            PartMember::Rel { expr, .. } | PartMember::Expr { expr, .. } => self.visit_expr(expr),
            PartMember::Minimize {
                expr, condition, ..
            }
            | PartMember::Maximize {
                expr, condition, ..
            } => {
                self.visit_expr(expr);
                self.visit_expr_opt(condition.as_ref());
            }
            PartMember::Connect { from, targets, .. } => {
                self.visit_expr_opt(from.index.as_ref());
                for t in targets {
                    self.visit_expr_opt(t.index.as_ref());
                }
            }
            PartMember::Join {
                targets,
                hosts,
                options,
                entries,
                ..
            } => {
                for t in targets {
                    self.visit_expr(t);
                }
                for h in hosts {
                    self.visit_expr(h);
                }
                for opt in options {
                    self.visit_expr(&opt.value);
                }
                for entry in entries {
                    self.visit_expr(&entry.target);
                    for opt in &entry.options {
                        self.visit_expr(&opt.value);
                    }
                }
            }
            PartMember::Case { members, .. } => {
                for inner in members {
                    self.visit_member(inner);
                }
            }
            PartMember::Sweep {
                range,
                step,
                members,
                ..
            } => {
                self.visit_expr(range);
                self.visit_expr_opt(step.as_ref());
                for inner in members {
                    self.visit_member(inner);
                }
            }
            PartMember::If {
                cond,
                then_members,
                else_members,
                ..
            } => {
                self.visit_expr(cond);
                for inner in then_members {
                    self.visit_member(inner);
                }
                for inner in else_members {
                    self.visit_member(inner);
                }
            }
        }
    }

    fn visit_item(&mut self, item: &Item) {
        for attr in &item.attrs {
            for arg in &attr.args {
                self.visit_expr(&arg.value);
            }
        }
        match &item.kind {
            ItemKind::Part(part) => {
                self.visit_params(&part.params);
                self.visit_contracts(&part.contracts);
                self.visit_expr_opt(part.decreases.as_ref());
                for member in &part.members {
                    self.visit_member(member);
                }
            }
            ItemKind::Fn(func) => {
                self.visit_params(&func.params);
                self.visit_contracts(&func.contracts);
                self.visit_expr_opt(func.decreases.as_ref());
                self.visit_expr(&func.body);
            }
            ItemKind::Unit(unit) => self.visit_expr(&unit.value),
            ItemKind::Test(test) => {
                self.visit_params(&test.params);
                for stmt in &test.body {
                    self.visit_stmt(stmt);
                }
            }
            ItemKind::Invariant(inv) => {
                self.visit_origin_opt(&inv.name, inv.origin.as_ref());
                self.visit_params(&inv.params);
                self.visit_expr(&inv.body);
            }
            ItemKind::Prop(prop) => {
                self.visit_origin_opt(&prop.name, prop.origin.as_ref());
                for param in &prop.params {
                    self.visit_expr_opt(param.domain.as_ref());
                }
                self.visit_expr(&prop.body);
            }
            ItemKind::Layer(layer) => {
                for binding in &layer.bindings {
                    match binding {
                        LayerBinding::Value { value, .. } => self.visit_expr(value),
                        LayerBinding::Method { decl, .. } => {
                            self.visit_params(&decl.params);
                            self.visit_contracts(&decl.contracts);
                            self.visit_expr_opt(decl.decreases.as_ref());
                            self.visit_expr(&decl.body);
                        }
                    }
                }
            }
            ItemKind::Port(port) => {
                for field in &port.fields {
                    self.visit_expr_opt(field.default.as_ref());
                }
            }
            ItemKind::Trait(tr) => {
                for field in &tr.fields {
                    if let TraitField::Method {
                        params,
                        default_body,
                        ..
                    } = field
                    {
                        self.visit_params(params);
                        self.visit_expr_opt(default_body.as_ref());
                    }
                }
            }
            ItemKind::Type(ty) => self.visit_expr_opt(ty.refinement.as_ref()),
            ItemKind::Spec(spec) => {
                self.visit_origin_opt(&spec.name, spec.header_origin.as_ref());
                self.visit_origin_opt(&spec.name, spec.origin.as_ref());
                for inv in &spec.invariants {
                    self.visit_expr(&inv.expr);
                    self.visit_origin_opt("", inv.origin.as_ref());
                }
            }
            ItemKind::Package(manifest) | ItemKind::Workspace(manifest) => {
                for field in &manifest.fields {
                    self.visit_expr(&field.value);
                }
                for pin in &manifest.standards {
                    self.visit_expr(&pin.edition);
                }
                for view in &manifest.views {
                    for field in &view.fields {
                        self.visit_expr(&field.value);
                    }
                }
            }
            ItemKind::Use(_) | ItemKind::Enum(_) => {}
        }
    }
}

pub fn settle_assumption(
    source: &str,
    binding_name: &str,
    new_origin: &str,
) -> Result<RewriteOutput, RewriteError> {
    validate_binding_name(binding_name)?;
    let replacement = validate_settled_origin(new_origin)?;
    let parsed = parse(source);
    let mut visitor = Visitor {
        target: binding_name,
        replacement: &replacement,
        edits: Vec::new(),
    };
    for item in &parsed.file.items {
        visitor.visit_item(item);
    }
    finalize_rewrite(source, &parsed, &visitor.edits)
}
