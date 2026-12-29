use std::collections::BTreeMap;

use crate::front::syntax::{Expr, PartDecl, PartMember, Stmt};

use crate::front::check::error::CheckError;
use crate::front::check::resolve::SymbolTable;
use crate::front::check::termination::{CallEdge, GuardFact, extract_guards, verify_recursive_call};

pub(crate) fn walk_members(
    part: &PartDecl,
    members: &[PartMember],
    table: &SymbolTable,
    guards: &[GuardFact],
    bindings: &mut BTreeMap<String, Expr>,
    is_rec: &mut bool,
    call_edges: &mut Vec<CallEdge>,
) -> Result<(), CheckError> {
    for m in members {
        match m {
            PartMember::Attributed { member, .. } => {
                walk_members(
                    part,
                    std::slice::from_ref(member.as_ref()),
                    table,
                    guards,
                    bindings,
                    is_rec,
                    call_edges,
                )?;
            }
            PartMember::Let { name, value, .. } | PartMember::Assign { name, value, .. } => {
                walk_expr(part, value, table, guards, bindings, is_rec, call_edges)?;
                if !name.is_empty() {
                    bindings.insert(name.clone(), value.clone());
                }
            }
            PartMember::Eq {
                lhs, rhs, within, ..
            } => {
                walk_expr(part, lhs, table, guards, bindings, is_rec, call_edges)?;
                walk_expr(part, rhs, table, guards, bindings, is_rec, call_edges)?;
                if let Some(w) = within {
                    walk_expr(part, w, table, guards, bindings, is_rec, call_edges)?;
                }
            }
            PartMember::Minimize {
                expr, condition, ..
            }
            | PartMember::Maximize {
                expr, condition, ..
            } => {
                walk_expr(part, expr, table, guards, bindings, is_rec, call_edges)?;
                if let Some(c) = condition {
                    walk_expr(part, c, table, guards, bindings, is_rec, call_edges)?;
                }
            }
            PartMember::Rel { expr, .. }
            | PartMember::Invariant { expr, .. }
            | PartMember::Expr { expr, .. } => {
                walk_expr(part, expr, table, guards, bindings, is_rec, call_edges)?;
            }
            PartMember::Join {
                targets,
                hosts,
                options,
                entries,
                ..
            } => {
                for t in targets {
                    walk_expr(part, t, table, guards, bindings, is_rec, call_edges)?;
                }
                for h in hosts {
                    walk_expr(part, h, table, guards, bindings, is_rec, call_edges)?;
                }
                for opt in options {
                    walk_expr(part, &opt.value, table, guards, bindings, is_rec, call_edges)?;
                }
                for entry in entries {
                    walk_expr(
                        part,
                        &entry.target,
                        table,
                        guards,
                        bindings,
                        is_rec,
                        call_edges,
                    )?;
                    for opt in &entry.options {
                        walk_expr(part, &opt.value, table, guards, bindings, is_rec, call_edges)?;
                    }
                }
            }
            PartMember::Case { members, .. } => {
                let mut cb = bindings.clone();
                walk_members(part, members, table, guards, &mut cb, is_rec, call_edges)?;
            }
            PartMember::Sweep {
                range,
                step,
                members,
                ..
            } => {
                walk_expr(part, range, table, guards, bindings, is_rec, call_edges)?;
                if let Some(s) = step {
                    walk_expr(part, s, table, guards, bindings, is_rec, call_edges)?;
                }
                let mut sb = bindings.clone();
                walk_members(part, members, table, guards, &mut sb, is_rec, call_edges)?;
            }
            PartMember::If {
                cond,
                then_members,
                else_members,
                ..
            } => {
                walk_expr(part, cond, table, guards, bindings, is_rec, call_edges)?;
                let mut tg = guards.to_vec();
                extract_guards(cond, false, &mut tg);
                let mut tb = bindings.clone();
                walk_members(part, then_members, table, &tg, &mut tb, is_rec, call_edges)?;
                if !else_members.is_empty() {
                    let mut eg = guards.to_vec();
                    extract_guards(cond, true, &mut eg);
                    let mut eb = bindings.clone();
                    walk_members(part, else_members, table, &eg, &mut eb, is_rec, call_edges)?;
                }
            }
            PartMember::Port { args, .. } => {
                for a in args {
                    walk_expr(part, a, table, guards, bindings, is_rec, call_edges)?;
                }
            }
            PartMember::Solve { domain, guess, .. } => {
                if let Some(d) = domain {
                    walk_expr(part, d, table, guards, bindings, is_rec, call_edges)?;
                }
                if let Some(g) = guess {
                    walk_expr(part, g, table, guards, bindings, is_rec, call_edges)?;
                }
            }
            PartMember::Connect { from, targets, .. } => {
                if let Some(ref idx) = from.index {
                    walk_expr(part, idx, table, guards, bindings, is_rec, call_edges)?;
                }
                for t in targets {
                    if let Some(ref idx) = t.index {
                        walk_expr(part, idx, table, guards, bindings, is_rec, call_edges)?;
                    }
                }
            }
        }
    }
    Ok(())
}

fn walk_expr(
    part: &PartDecl,
    expr: &Expr,
    table: &SymbolTable,
    guards: &[GuardFact],
    bindings: &BTreeMap<String, Expr>,
    is_rec: &mut bool,
    call_edges: &mut Vec<CallEdge>,
) -> Result<(), CheckError> {
    match expr {
        Expr::StructLit {
            target,
            fields,
            spread,
            span,
        } => {
            if let Some(name) = target.segments.last() {
                if name == &part.name {
                    *is_rec = true;
                    let args: Vec<(Option<String>, &Expr)> = fields
                        .iter()
                        .filter_map(|f| f.value.as_ref().map(|v| (Some(f.name.clone()), v)))
                        .collect();
                    verify_recursive_call(part, &args, guards, bindings, *span)?;
                } else if table.parts.contains_key(name) {
                    call_edges.push((part.name.clone(), name.clone(), !guards.is_empty(), *span));
                }
            }
            for f in fields {
                if let Some(ref v) = f.value {
                    walk_expr(part, v, table, guards, bindings, is_rec, call_edges)?;
                }
            }
            if let Some(s) = spread {
                walk_expr(part, s, table, guards, bindings, is_rec, call_edges)?;
            }
            Ok(())
        }
        Expr::Call {
            callee,
            args,
            arg_names,
            span,
            ..
        } => {
            if let Expr::Ident { name, .. } = callee.as_ref() {
                if name == &part.name {
                    *is_rec = true;
                    let cargs: Vec<(Option<String>, &Expr)> = args
                        .iter()
                        .enumerate()
                        .map(|(idx, a)| (arg_names.get(idx).cloned().flatten(), a))
                        .collect();
                    verify_recursive_call(part, &cargs, guards, bindings, *span)?;
                } else if table.parts.contains_key(name) {
                    call_edges.push((part.name.clone(), name.clone(), !guards.is_empty(), *span));
                }
            }
            for a in args {
                walk_expr(part, a, table, guards, bindings, is_rec, call_edges)?;
            }
            Ok(())
        }
        Expr::If {
            cond,
            then_branch,
            else_branch,
            ..
        } => {
            walk_expr(part, cond, table, guards, bindings, is_rec, call_edges)?;
            let mut tg = guards.to_vec();
            extract_guards(cond, false, &mut tg);
            walk_expr(part, then_branch, table, &tg, bindings, is_rec, call_edges)?;
            if let Some(eb) = else_branch {
                let mut eg = guards.to_vec();
                extract_guards(cond, true, &mut eg);
                walk_expr(part, eb, table, &eg, bindings, is_rec, call_edges)?;
            }
            Ok(())
        }
        Expr::Block { stmts, tail, .. } => {
            let mut local = bindings.clone();
            for s in stmts {
                match s {
                    Stmt::Let { name, value, .. } => {
                        walk_expr(part, value, table, guards, &local, is_rec, call_edges)?;
                        if !name.is_empty() {
                            local.insert(name.clone(), value.clone());
                        }
                    }
                    Stmt::Eq {
                        lhs, rhs, within, ..
                    } => {
                        walk_expr(part, lhs, table, guards, &local, is_rec, call_edges)?;
                        walk_expr(part, rhs, table, guards, &local, is_rec, call_edges)?;
                        if let Some(w) = within {
                            walk_expr(part, w, table, guards, &local, is_rec, call_edges)?;
                        }
                    }
                    Stmt::Solve { domain, guess, .. } => {
                        if let Some(d) = domain {
                            walk_expr(part, d, table, guards, &local, is_rec, call_edges)?;
                        }
                        if let Some(g) = guess {
                            walk_expr(part, g, table, guards, &local, is_rec, call_edges)?;
                        }
                    }
                    Stmt::Connect { from, targets, .. } => {
                        if let Some(ref idx) = from.index {
                            walk_expr(part, idx, table, guards, &local, is_rec, call_edges)?;
                        }
                        for t in targets {
                            if let Some(ref idx) = t.index {
                                walk_expr(part, idx, table, guards, &local, is_rec, call_edges)?;
                            }
                        }
                    }
                    Stmt::Rel { expr: e, .. }
                    | Stmt::Invariant { expr: e, .. }
                    | Stmt::Expr { expr: e, .. } => {
                        walk_expr(part, e, table, guards, &local, is_rec, call_edges)?;
                    }
                }
            }
            if let Some(t) = tail {
                walk_expr(part, t, table, guards, &local, is_rec, call_edges)?;
            }
            Ok(())
        }
        Expr::Provide { body, .. }
        | Expr::Origin { expr: body, .. }
        | Expr::Paren { inner: body, .. }
        | Expr::Unary { expr: body, .. }
        | Expr::Fit { value: body, .. }
        | Expr::Cast { expr: body, .. }
        | Expr::Anchor { target: body, .. }
        | Expr::Field { target: body, .. }
        | Expr::FactoredUnit { expr: body, .. }
        | Expr::Lambda { body, .. } => {
            walk_expr(part, body, table, guards, bindings, is_rec, call_edges)
        }
        Expr::Placed {
            value,
            hosts,
            options,
            ..
        } => {
            walk_expr(part, value, table, guards, bindings, is_rec, call_edges)?;
            for h in hosts {
                walk_expr(part, h, table, guards, bindings, is_rec, call_edges)?;
            }
            for opt in options {
                walk_expr(part, &opt.value, table, guards, bindings, is_rec, call_edges)?;
            }
            Ok(())
        }
        Expr::Tolerance { value, tol, .. } => {
            walk_expr(part, value, table, guards, bindings, is_rec, call_edges)?;
            walk_expr(part, &tol.delta, table, guards, bindings, is_rec, call_edges)
        }
        Expr::AsymTolerance {
            base, upper, lower, ..
        } => {
            walk_expr(part, base, table, guards, bindings, is_rec, call_edges)?;
            walk_expr(part, upper, table, guards, bindings, is_rec, call_edges)?;
            walk_expr(part, lower, table, guards, bindings, is_rec, call_edges)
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
            walk_expr(part, lhs, table, guards, bindings, is_rec, call_edges)?;
            walk_expr(part, rhs, table, guards, bindings, is_rec, call_edges)
        }
        Expr::Match { scrutinee, arms, .. } => {
            walk_expr(part, scrutinee, table, guards, bindings, is_rec, call_edges)?;
            for arm in arms {
                if let Some(ref g) = arm.guard {
                    walk_expr(part, g, table, guards, bindings, is_rec, call_edges)?;
                }
                walk_expr(part, &arm.body, table, guards, bindings, is_rec, call_edges)?;
            }
            Ok(())
        }
        Expr::For {
            iter, filter, body, ..
        }
        | Expr::Quantifier {
            iter, filter, body, ..
        } => {
            walk_expr(part, iter, table, guards, bindings, is_rec, call_edges)?;
            if let Some(f) = filter {
                walk_expr(part, f, table, guards, bindings, is_rec, call_edges)?;
            }
            walk_expr(part, body, table, guards, bindings, is_rec, call_edges)
        }
        Expr::List { items, .. } | Expr::Tuple { items, .. } => {
            for it in items {
                walk_expr(part, it, table, guards, bindings, is_rec, call_edges)?;
            }
            Ok(())
        }
        _ => Ok(()),
    }
}
