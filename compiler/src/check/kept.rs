use std::collections::BTreeSet;

use crate::check::error::CheckError;
use crate::check::hir::Ty;
use crate::check::near::{listed, meant};
use crate::check::say;
use crate::check::typeck::foreign::type_in;
use crate::check::typeck::inputs::taught;
use crate::eval::Program;
use crate::syntax::ast::walk::{each_member_expr, each_stmt_expr};
use crate::syntax::{
    BinaryOp, Expr, File, FnDecl, ItemKind, LayerBinding, LayerDecl, Param, PartMember, Path, Span, Stmt, TestDecl,
    TraitField, TypeExpr, TypeParam, UnaryOp, UseTarget, format_expr,
};

struct Kept<'a> {
    program: &'a Program,
    found: Vec<CheckError>,
}

fn is_rule(expr: &Expr) -> bool {
    match expr {
        Expr::Paren { inner, .. } => is_rule(inner),
        Expr::Unary { op: UnaryOp::Not, .. } => true,
        Expr::Binary { op, .. } => matches!(
            op,
            BinaryOp::Or
                | BinaryOp::And
                | BinaryOp::Eq
                | BinaryOp::Ne
                | BinaryOp::Lt
                | BinaryOp::Le
                | BinaryOp::Gt
                | BinaryOp::Ge
                | BinaryOp::In
        ),
        _ => false,
    }
}

impl Kept<'_> {
    fn once<'n>(&mut self, of: &str, names: impl IntoIterator<Item = (&'n str, Span)>) {
        let mut seen = BTreeSet::new();
        for (name, span) in names {
            if !seen.insert(name) {
                self.found.push(taught(format!("{of} has `{name}` twice"), span));
            }
        }
    }

    fn params(&mut self, of: &str, params: &[Param], generic: &[TypeParam]) {
        self.once(&format!("`{of}`"), params.iter().map(|one| (one.name.as_str(), one.span)));
        generic.iter().for_each(|one| self.traits(&one.bounds));
    }

    fn traits(&mut self, bounds: &[Path]) {
        for path in bounds {
            if let Some(name) = path.segments.last()
                && self.program.find_trait(0, name).is_none()
            {
                self.found.push(taught(format!("there is no trait `{name}` here"), path.span));
            }
        }
    }

    fn unread(&mut self, expr: &Expr) {
        if is_rule(expr) {
            let rule = format_expr(expr);
            let message = format!("nothing checks `{rule}` on a line of its own; write `require {rule}`");
            self.found.push(taught(message, expr.span()));
        }
    }

    fn stmts(&mut self, stmts: &[Stmt]) {
        for stmt in stmts {
            if let Stmt::Expr { expr, .. } = stmt {
                self.unread(expr);
            }
            each_stmt_expr(stmt, &mut |one| self.expr(one));
        }
    }

    fn expr(&mut self, expr: &Expr) {
        if let Expr::Block { stmts, tail, .. } = expr {
            self.stmts(stmts);
            tail.iter().for_each(|last| self.expr(last));
            return;
        }
        expr.each_child(&mut |child| self.expr(child));
    }

    fn members(&mut self, members: &[PartMember]) {
        for member in members {
            match member {
                PartMember::Attributed { attrs, member, .. } => {
                    self.attributes(attrs.iter().map(|one| (one.name.as_str(), one.span)));
                    self.members(core::slice::from_ref(member.as_ref()));
                }
                PartMember::If { then_members, else_members, .. } => {
                    self.members(then_members);
                    self.members(else_members);
                }
                PartMember::Expr { expr, .. } => self.unread(expr),
                PartMember::Join { options, entries, .. } => {
                    for list in core::iter::once(options).chain(entries.iter().map(|one| &one.options)) {
                        self.once("this join", list.iter().map(|one| (one.name.as_str(), one.span)));
                    }
                }
                _ => {}
            }
        }
    }

    fn attributes<'n>(&mut self, attrs: impl Iterator<Item = (&'n str, Span)>) {
        self.found.extend(attrs.map(|(name, span)| taught(format!("nothing reads `@{name}`; take it away"), span)));
    }

    fn function(&mut self, decl: &FnDecl) {
        self.params(&decl.name, &decl.params, &decl.type_params);
        self.expr(&decl.body);
    }

    fn test(&mut self, decl: &TestDecl) {
        let of = format!("the test `{}`", decl.name);
        self.once(&of, decl.params.iter().map(|one| (one.name.as_str(), one.span)));
        match decl.body.split_last() {
            Some((Stmt::Expr { expr, .. }, before)) => {
                self.stmts(before);
                self.expr(expr);
            }
            _ => self.stmts(&decl.body),
        }
    }

    fn layer<'d>(&mut self, decl: &'d LayerDecl) {
        let given = |one: &'d LayerBinding| match one {
            LayerBinding::Value { name, span, .. } => (name.clone(), *span, None),
            LayerBinding::Method { decl, span } => (decl.name.clone(), *span, Some(decl.as_ref())),
        };
        let given: Vec<(String, Span, Option<&FnDecl>)> = decl.bindings.iter().map(given).collect();
        self.once(&format!("`{}`", decl.name), given.iter().map(|one| (one.0.as_str(), one.1)));
        for binding in &decl.bindings {
            match binding {
                LayerBinding::Value { value, .. } => self.expr(value),
                LayerBinding::Method { decl, .. } => self.function(decl),
            }
        }
        let offered = decl.trait_path.segments.last();
        let Some(home) = offered.and_then(|name| self.program.find_trait(0, name)) else {
            return;
        };
        let Some(wanted) = self.program.modules.get(home.module).and_then(|from| from.traits.get(&home.name)) else {
            return;
        };
        let types = |home: usize, params: &[Param], gives: Option<&TypeExpr>| -> Vec<Ty> {
            let read = |ty: &TypeExpr| type_in(self.program, home, ty, &BTreeSet::new(), 0);
            params.iter().map(|one| read(&one.ty)).chain(gives.map(read)).collect()
        };
        let mut known = Vec::new();
        let mut missing = Vec::new();
        for field in &wanted.fields {
            let (name, shape, need) = match field {
                TraitField::Field { name, .. } => (name, None, true),
                TraitField::Method { name, params, ret_ty, default_body, .. } => {
                    (name, Some((params, ret_ty)), default_body.is_none())
                }
                TraitField::AssocType { .. } => continue,
            };
            known.push(name.as_str());
            match given.iter().find(|one| one.0 == *name) {
                None if need => missing.push(name.as_str()),
                Some((_, span, Some(own))) => {
                    let Some((params, gives)) = shape else {
                        continue;
                    };
                    let (wants, has) = (params.len(), own.params.len());
                    let pairs = types(home.module, params, gives.as_ref()).into_iter();
                    let mut pairs = pairs.zip(types(0, &own.params, own.ret_ty.as_ref()));
                    let other = |(a, b): &(Ty, Ty)| a != b && !matches!((a, b), (Ty::Unknown, _) | (_, Ty::Unknown));
                    if wants != has {
                        let message = format!("`{name}` takes {wants} inputs in `{}` and {has} here", wanted.name);
                        self.found.push(taught(message, *span));
                    } else if let Some((want, got)) = pairs.find(other) {
                        let (want, got) = (say::kind(&want), say::kind(&got));
                        let message = format!("`{name}` has {want} in `{}` and {got} here", wanted.name);
                        self.found.push(taught(message, *span));
                    }
                }
                _ => {}
            }
        }
        if !missing.is_empty() {
            let message = format!("`{}` does not give {}, which `{}` asks for", decl.name, listed(missing), wanted.name);
            self.found.push(taught(message, decl.span));
        }
        for (name, span, _) in &given {
            if !known.contains(&name.as_str()) {
                let near = meant(name, known.iter().copied());
                self.found.push(taught(format!("`{}` has no `{name}`{near}", wanted.name), *span));
            }
        }
    }

    fn private(&mut self, name: &str, span: Span) {
        let own = self.program.modules.first().and_then(|own| own.uses.get(name));
        let Some((module, original)) = own else {
            return;
        };
        if self.program.modules.get(*module).is_some_and(|from| from.hidden.contains(original)) {
            let message = format!("`{name}` is private to its file; write `pub` before it there to use it here");
            self.found.push(taught(message, span));
        }
    }
}

pub(crate) fn unkept(program: &Program, file: &File) -> Vec<CheckError> {
    let mut kept = Kept {
        program,
        found: Vec::new(),
    };
    for item in &file.items {
        kept.attributes(item.attrs.iter().map(|one| (one.name.as_str(), one.span)));
        match &item.kind {
            ItemKind::Part(decl) => {
                kept.params(&decl.name, &decl.params, &decl.type_params);
                kept.members(&decl.members);
                decl.members.iter().for_each(|one| each_member_expr(one, &mut |expr| kept.expr(expr)));
            }
            ItemKind::Fn(decl) => kept.function(decl),
            ItemKind::Port(decl) => {
                kept.once(&format!("`{}`", decl.name), decl.fields.iter().map(|one| (one.name.as_str(), one.span)));
            }
            ItemKind::Enum(decl) => {
                kept.once(&format!("`{}`", decl.name), decl.variants.iter().map(|one| (one.as_str(), decl.span)));
            }
            ItemKind::Trait(decl) => {
                for field in &decl.fields {
                    if let TraitField::AssocType { bounds, .. } = field {
                        kept.traits(bounds);
                    }
                }
            }
            ItemKind::Layer(decl) => kept.layer(decl),
            ItemKind::Test(decl) => kept.test(decl),
            ItemKind::Use(decl) => match &decl.target {
                UseTarget::Plain => {
                    decl.path.segments.last().into_iter().for_each(|name| kept.private(name, decl.span));
                }
                UseTarget::Group(items) => items.iter().for_each(|one| kept.private(&one.name, one.span)),
            },
            _ => {}
        }
    }
    let tests = file.items.iter().filter_map(|item| match &item.kind {
        ItemKind::Test(decl) => Some((decl.name.as_str(), decl.span)),
        _ => None,
    });
    kept.once("this file", tests);
    kept.found
}
