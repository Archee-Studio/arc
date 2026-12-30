pub(crate) mod walk;

use std::collections::BTreeMap;

use crate::syntax::{BinaryOp, Expr, PartDecl, Span, UnaryOp};

use crate::check::error::CheckError;
use crate::check::resolve::SymbolTable;
use crate::check::termination::walk::{walk_expr, walk_members};
use crate::check::typeck::ops::parse_int_literal;

pub(crate) type CallEdge = (String, String, bool, Span);

#[derive(Debug, Clone)]
pub(crate) struct GuardFact {
    pub(crate) param: String,
    pub(crate) min_exclusive_zero: bool,
}

pub(crate) fn extract_guards(cond: &Expr, negated: bool, out: &mut Vec<GuardFact>) {
    match cond {
        Expr::Paren { inner, .. } => extract_guards(inner, negated, out),
        Expr::Unary {
            op: UnaryOp::Not,
            expr,
            ..
        } => extract_guards(expr, !negated, out),
        Expr::Binary {
            op: BinaryOp::And,
            lhs,
            rhs,
            ..
        } if !negated => {
            extract_guards(lhs, false, out);
            extract_guards(rhs, false, out);
        }
        Expr::Binary {
            op: BinaryOp::Or,
            lhs,
            rhs,
            ..
        } if negated => {
            extract_guards(lhs, true, out);
            extract_guards(rhs, true, out);
        }
        Expr::Binary { op, lhs, rhs, .. } => {
            let eff_op = if negated {
                match op {
                    BinaryOp::Lt => BinaryOp::Ge,
                    BinaryOp::Le => BinaryOp::Gt,
                    BinaryOp::Gt => BinaryOp::Le,
                    BinaryOp::Ge => BinaryOp::Lt,
                    BinaryOp::Eq => BinaryOp::Ne,
                    BinaryOp::Ne => BinaryOp::Eq,
                    _ => return,
                }
            } else {
                *op
            };
            if let (Some(name), Some(val)) = (ident_name(lhs), int_literal(rhs)) {
                let valid = matches!((eff_op, val), (BinaryOp::Gt, v) if v >= 0)
                    || matches!((eff_op, val), (BinaryOp::Ge, v) if v >= 1)
                    || matches!((eff_op, val), (BinaryOp::Ne, 0));
                if valid {
                    out.push(GuardFact {
                        param: name,
                        min_exclusive_zero: true,
                    });
                }
            } else if let (Some(val), Some(name)) = (int_literal(lhs), ident_name(rhs)) {
                let valid = matches!((eff_op, val), (BinaryOp::Lt, v) if v >= 0)
                    || matches!((eff_op, val), (BinaryOp::Le, v) if v >= 1);
                if valid {
                    out.push(GuardFact {
                        param: name,
                        min_exclusive_zero: true,
                    });
                }
            }
        }
        _ => {}
    }
}

fn ident_name(expr: &Expr) -> Option<String> {
    match expr {
        Expr::Ident { name, .. } => Some(name.clone()),
        Expr::Paren { inner, .. } | Expr::Origin { expr: inner, .. } => ident_name(inner),
        _ => None,
    }
}

fn int_literal(expr: &Expr) -> Option<i64> {
    match expr {
        Expr::Int { raw, .. } => parse_int_literal(raw).and_then(|v| i64::try_from(v).ok()),
        Expr::Paren { inner, .. } => int_literal(inner),
        Expr::Unary {
            op: UnaryOp::Neg,
            expr,
            ..
        } => int_literal(expr).and_then(i64::checked_neg),
        _ => None,
    }
}

fn is_strictly_decreasing(
    arg: &Expr,
    param: &str,
    bindings: &BTreeMap<String, Expr>,
    depth: usize,
) -> bool {
    if depth >= 8 {
        return false;
    }
    match arg {
        Expr::Paren { inner, .. } | Expr::Origin { expr: inner, .. } => {
            is_strictly_decreasing(inner, param, bindings, depth.saturating_add(1))
        }
        Expr::Ident { name, .. } => match bindings.get(name) {
            Some(bound) => is_strictly_decreasing(bound, param, bindings, depth.saturating_add(1)),
            None => false,
        },
        Expr::Binary {
            op: BinaryOp::Sub,
            lhs,
            rhs,
            ..
        } => ident_name(lhs).as_deref() == Some(param) && int_literal(rhs).is_some_and(|v| v > 0),
        Expr::Binary {
            op: BinaryOp::Div,
            lhs,
            rhs,
            ..
        } => ident_name(lhs).as_deref() == Some(param) && int_literal(rhs).is_some_and(|v| v > 1),
        _ => false,
    }
}

pub(crate) fn verify_recursive_call(
    part: &PartDecl,
    args: &[(Option<String>, &Expr)],
    guards: &[GuardFact],
    bindings: &BTreeMap<String, Expr>,
    span: Span,
) -> Result<(), CheckError> {
    let bounded: Vec<&str> = guards
        .iter()
        .filter(|g| g.min_exclusive_zero && part.params.iter().any(|p| p.name == g.param))
        .map(|g| g.param.as_str())
        .collect();
    if bounded.is_empty() {
        return Err(CheckError::UnguardedRecursion {
            part: part.name.clone(),
            span,
        });
    }
    for &bparam in &bounded {
        let pos = part.params.iter().position(|p| p.name == bparam);
        let arg_expr = args.iter().enumerate().find_map(|(idx, (name, expr))| {
            if name.as_deref() == Some(bparam) || (name.is_none() && pos == Some(idx)) {
                Some(*expr)
            } else {
                None
            }
        });
        if let Some(expr) = arg_expr
            && is_strictly_decreasing(expr, bparam, bindings, 0)
        {
            return Ok(());
        }
    }
    let first_param = bounded.first().copied().unwrap_or(part.name.as_str());
    Err(CheckError::NonDecreasingRecursion {
        part: part.name.clone(),
        param: first_param.to_owned(),
        span,
    })
}

pub(crate) fn check_part_termination(
    part: &PartDecl,
    table: &SymbolTable,
    call_edges: &mut Vec<CallEdge>,
) -> Result<bool, CheckError> {
    let mut is_rec = false;
    let guards = Vec::new();
    let mut bindings = BTreeMap::new();
    walk_members(
        part,
        &part.members,
        table,
        &guards,
        &mut bindings,
        &mut is_rec,
        call_edges,
    )?;
    for rule in &part.contracts {
        walk_expr(part, &rule.expr, table, &guards, &mut bindings, &mut is_rec, call_edges)?;
    }
    Ok(is_rec)
}

pub(crate) fn check_mutual_recursion(edges: &[CallEdge]) -> Result<(), CheckError> {
    let mut adj: BTreeMap<&str, Vec<(&str, bool, Span)>> = BTreeMap::new();
    for (from, to, guarded, span) in edges {
        adj.entry(from.as_str())
            .or_default()
            .push((to.as_str(), *guarded, *span));
    }
    let nodes: Vec<&str> = adj.keys().copied().collect();
    for start in nodes {
        let mut stack = Vec::new();
        if let Some(nexts) = adj.get(start) {
            for &(to, guarded, span) in nexts {
                stack.push((to, guarded, vec![start], span));
            }
        }
        while let Some((curr, any_guarded, path, span)) = stack.pop() {
            if curr == start {
                if !any_guarded {
                    return Err(CheckError::UnguardedRecursion {
                        part: start.to_owned(),
                        span,
                    });
                }
                continue;
            }
            if path.contains(&curr) {
                continue;
            }
            if let Some(nexts) = adj.get(curr) {
                for &(to, guarded, nspan) in nexts {
                    let mut next_path = path.clone();
                    next_path.push(curr);
                    stack.push((to, any_guarded || guarded, next_path, nspan));
                }
            }
        }
    }
    Ok(())
}
