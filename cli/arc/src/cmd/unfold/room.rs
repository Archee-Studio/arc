use std::collections::{BTreeMap, BTreeSet};

use arc_compiler::eval::{EvaluatedPart, Program};
use arc_compiler::syntax::{BinaryOp, Expr, PartDecl, PartMember, format_expr};

pub(super) const DEEP: usize = 24;

pub(super) type Paths = BTreeSet<String>;
pub(super) type FoundCall<'e> = (&'e [Expr], &'e [Option<String>], usize, PartDecl);

#[derive(Clone)]
pub(super) enum Given {
    Same(String),
    From(Paths),
}

pub(super) struct Room<'a> {
    pub part: &'a EvaluatedPart,
    pub home: usize,
    pub decl: Option<&'a PartDecl>,
    pub given: BTreeMap<String, Given>,
}

pub(super) struct Chain {
    pub text: String,
    pub paths: Paths,
    pub own: String,
    pub exact: Option<String>,
}

pub(super) fn flat<'a>(members: &'a [PartMember], out: &mut Vec<&'a PartMember>) {
    for member in members {
        match member {
            PartMember::Attributed { member, .. } => flat(std::slice::from_ref(member), out),
            PartMember::If { then_members, else_members, .. } => {
                flat(then_members, out);
                flat(else_members, out);
            }
            other => out.push(other),
        }
    }
}

pub(super) fn members(decl: Option<&PartDecl>) -> Vec<&PartMember> {
    let mut out = Vec::new();
    if let Some(decl) = decl {
        flat(&decl.members, &mut out);
    }
    out
}

pub(super) fn head(expr: &Expr) -> Option<(&str, Vec<&str>)> {
    match expr {
        Expr::Ident { name, .. } => Some((name, Vec::new())),
        Expr::Field { target, name, .. } => {
            let (first, mut rest) = head(target)?;
            rest.push(name);
            Some((first, rest))
        }
        Expr::Paren { inner, .. } => head(inner),
        _ => None,
    }
}

pub(super) fn either<'e>(expr: &'e Expr, out: &mut Vec<&'e Expr>) {
    match expr {
        Expr::Binary { op: BinaryOp::Or, lhs, rhs, .. } => {
            either(lhs, out);
            either(rhs, out);
        }
        Expr::Paren { inner, .. } => either(inner, out),
        other => out.push(other),
    }
}

pub(super) fn joined(base: &str, rest: &[&str]) -> String {
    rest.iter().fold(base.to_owned(), |path, name| format!("{path}.{name}"))
}

impl Room<'_> {
    pub(super) fn value(&self, name: &str) -> Option<&Expr> {
        members(self.decl).into_iter().find_map(|member| match member {
            PartMember::Let { name: own, value, .. } | PartMember::Assign { name: own, value, .. } if own == name => Some(value),
            _ => None,
        })
    }

    pub(super) fn is_let(&self, name: &str) -> bool {
        members(self.decl).iter().any(|member| matches!(member, PartMember::Let { name: own, .. } if own == name))
    }

    pub(super) fn knows(&self, name: &str) -> bool {
        self.part.fields.contains_key(name) || self.part.children.contains_key(name)
    }

    pub(super) fn follow(&self, name: &str, rest: &[&str], deep: usize, out: &mut Paths) {
        match self.given.get(name) {
            Some(Given::Same(path)) => {
                out.insert(joined(path, rest));
            }
            Some(Given::From(paths)) => {
                out.extend(paths.iter().cloned());
                out.insert(joined(&format!("{}.{name}", self.part.path), rest));
            }
            None => {
                let value = self.value(name).filter(|_| deep > 0);
                match value.map(|value| (value, head(value))) {
                    Some((_, Some((first, mut more)))) if first != name && self.is_let(name) => {
                        more.extend(rest);
                        self.follow(first, &more, deep.saturating_sub(1), out);
                    }
                    Some((value, _)) if self.is_let(name) => self.gather(value, deep.saturating_sub(1), out),
                    _ if self.knows(name) => {
                        out.insert(joined(&format!("{}.{name}", self.part.path), rest));
                    }
                    _ => {}
                }
            }
        }
    }

    pub(super) fn exact(&self, name: &str, rest: &[&str], deep: usize) -> Option<String> {
        match self.given.get(name) {
            Some(Given::Same(path)) => Some(joined(path, rest)),
            Some(Given::From(_)) => None,
            None => {
                let (first, mut more) = self.value(name).filter(|_| deep > 0 && self.is_let(name)).and_then(head)?;
                more.extend(rest);
                if first == name { None } else { self.exact(first, &more, deep.saturating_sub(1)) }
            }
        }
    }

    pub(super) fn gather(&self, expr: &Expr, deep: usize, out: &mut Paths) {
        if let Some((first, rest)) = head(expr) {
            self.follow(first, &rest, deep, out);
            return;
        }
        if let Expr::Call { args, .. } = expr {
            args.iter().for_each(|arg| self.gather(arg, deep, out));
            return;
        }
        expr.each_child(&mut |child| self.gather(child, deep, out));
    }

    pub(super) fn reads(&self, expr: &Expr) -> Paths {
        let mut out = Paths::new();
        self.gather(expr, DEEP, &mut out);
        out
    }

    pub(super) fn wide(&self, expr: &Expr, deep: usize, out: &mut Paths) {
        if let Some((first, rest)) = head(expr) {
            let value = self.value(first).filter(|_| deep > 0 && rest.is_empty());
            match value.filter(|value| head(value).is_none_or(|(name, _)| name != first)) {
                Some(value) => self.wide(value, deep.saturating_sub(1), out),
                None => self.follow(first, &rest, DEEP, out),
            }
            return;
        }
        if let Expr::Call { args, .. } = expr {
            args.iter().for_each(|arg| self.wide(arg, deep, out));
            return;
        }
        expr.each_child(&mut |child| self.wide(child, deep, out));
    }

    pub(super) fn chains(&self, expr: &Expr, out: &mut Vec<Chain>) {
        if let Some((first, rest)) = head(expr) {
            let mut paths = Paths::new();
            self.follow(first, &rest, DEEP, &mut paths);
            let text = format_expr(expr);
            if !paths.is_empty() && !out.iter().any(|known| known.text == text) {
                let own = joined(&format!("{}.{first}", self.part.path), &rest);
                out.push(Chain { text, paths, own, exact: self.exact(first, &rest, DEEP) });
            }
            return;
        }
        if let Expr::Call { args, .. } = expr {
            args.iter().for_each(|arg| self.chains(arg, out));
            return;
        }
        expr.each_child(&mut |child| self.chains(child, out));
    }

    pub(super) fn call<'e>(&self, expr: &'e Expr, program: &Program, name: &str) -> Option<FoundCall<'e>> {
        if let Expr::Call { callee, args, arg_names, .. } = expr {
            let made = match callee.as_ref() {
                Expr::Ident { name, .. } => program.find_part(self.home, name),
                _ => None,
            };
            if let Some((home, decl)) = made.filter(|(_, decl)| decl.name == name) {
                return Some((args, arg_names, home, decl));
            }
        }
        let mut found = None;
        expr.each_child(&mut |child| {
            if found.is_none() {
                found = self.call(child, program, name);
            }
        });
        found
    }
}
