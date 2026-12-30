use std::collections::BTreeSet;

use arc_kernel::units::{Dims, Quantity};

use crate::eval::engine::expr::Evaluator;
use crate::eval::env::{Scope, Unknown};
use crate::eval::error::EvalError;
use crate::eval::value::Value;
use crate::solve::linear::solve_linear_system;
use crate::syntax::{BinaryOp, Expr, TypeExpr};

const SCAN: u16 = 96;
const ROUNDS: usize = 80;
const CLOSE: f64 = 1e-9;
const NUDGE: f64 = 1e-6;

struct Open {
    name: String,
    lo: f64,
    hi: f64,
    dims: Dims,
    closed: bool,
}

impl Open {
    fn at(&self, share: f64) -> f64 {
        if share >= 1.0 {
            self.hi
        } else {
            (self.hi - self.lo).mul_add(share, self.lo)
        }
    }
}

#[derive(Clone, Copy)]
struct Gap {
    off: f64,
    size: f64,
}

struct Equation<'a> {
    at: usize,
    lhs: &'a Expr,
    rhs: &'a Expr,
}

fn sides(expr: &Expr) -> Option<(&Expr, &Expr)> {
    match expr {
        Expr::Paren { inner, .. } => sides(inner),
        Expr::Binary {
            op: BinaryOp::Eq,
            lhs,
            rhs,
            ..
        } => Some((lhs, rhs)),
        _ => None,
    }
}

fn number(value: &Value) -> Option<f64> {
    match value.clone().bare() {
        Value::Qty(quantity) => Some(quantity.base),
        Value::Int(whole) => whole.to_string().parse().ok(),
        _ => None,
    }
}

fn stuck(scope: &Scope, name: &str, why: impl Into<String>) -> EvalError {
    EvalError::Unsolved {
        part: scope.path.clone(),
        name: name.to_owned(),
        why: why.into(),
    }
}

fn opened(
    evaluator: &mut Evaluator,
    scope: &mut Scope,
    name: &str,
    unknown: &Unknown,
) -> Result<Open, EvalError> {
    if let TypeExpr::Path { path, .. } = &unknown.ty
        && path.segments.last().is_some_and(|ty| ty == "Count" || ty == "Int")
    {
        return Err(stuck(scope, name, "whole numbers are not solved, give it a value"));
    }
    let Some(domain) = &unknown.domain else {
        return Err(stuck(scope, name, "give it a range, `in low..high`"));
    };
    match evaluator.eval_expr(scope, domain)? {
        Value::Range { lo, hi, dims, inclusive } if lo < hi => Ok(Open {
            name: name.to_owned(),
            lo,
            hi,
            dims: dims.unwrap_or(Dims::DIMENSIONLESS),
            closed: inclusive,
        }),
        _ => Err(stuck(scope, name, "its range is empty or has no numbers")),
    }
}

fn place(scope: &mut Scope, open: &Open, base: f64) -> Result<(), EvalError> {
    let value = Quantity::new(base, open.dims, false)?;
    let _ = scope.unknowns.remove(&open.name);
    let _ = scope.locals.insert(open.name.clone(), Value::Qty(value));
    Ok(())
}

fn gap(evaluator: &mut Evaluator, scope: &mut Scope, eq: &Equation<'_>) -> Result<Gap, EvalError> {
    let trying = core::mem::replace(&mut evaluator.trying, true);
    let lhs = evaluator.eval_expr(scope, eq.lhs);
    let rhs = evaluator.eval_expr(scope, eq.rhs);
    evaluator.trying = trying;
    let (lhs, rhs) = (lhs?, rhs?);
    match (number(&lhs), number(&rhs)) {
        (Some(left), Some(right)) => Ok(Gap {
            off: left - right,
            size: left.abs().max(right.abs()),
        }),
        _ => Err(EvalError::TypeMismatch {
            expected: "a number on both sides of an equation",
            actual: if number(&lhs).is_some() { rhs.kind_name() } else { lhs.kind_name() },
        }),
    }
}

fn gaps(
    evaluator: &mut Evaluator,
    scope: &Scope,
    open: &[Open],
    shares: &[f64],
    eqs: &[&Equation<'_>],
) -> Result<Vec<Gap>, EvalError> {
    let mut trial = scope.clone();
    for (one, share) in open.iter().zip(shares) {
        place(&mut trial, one, one.at(*share))?;
    }
    eqs.iter()
        .map(|eq| gap(evaluator, &mut trial, eq))
        .collect()
}

fn names_it(
    evaluator: &mut Evaluator,
    scope: &Scope,
    open: &[Open],
    name: &str,
    eq: &Equation<'_>,
) -> bool {
    [0.5, 0.25, 0.75].iter().any(|share| {
        let mut trial = scope.clone();
        for one in open.iter().filter(|one| one.name != name) {
            if place(&mut trial, one, one.at(*share)).is_err() {
                return false;
            }
        }
        matches!(
            gap(evaluator, &mut trial, eq),
            Err(EvalError::Unsolved { part, name: found, .. }) if part == scope.path && found == name
        )
    })
}

fn one_root(
    evaluator: &mut Evaluator,
    scope: &Scope,
    open: &Open,
    eq: &Equation<'_>,
) -> Result<f64, EvalError> {
    let open = core::slice::from_ref(open);
    let name = open.first().map(|one| one.name.as_str()).unwrap_or_default();
    let mut size = 0.0_f64;
    let mut last: Option<(f64, f64)> = None;
    let mut brackets = Vec::new();
    let mut failure = None;
    for step in 0..=SCAN {
        let share = f64::from(step) / f64::from(SCAN);
        let found = match gaps(evaluator, scope, open, &[share], &[eq]) {
            Ok(found) => found.first().copied(),
            Err(err @ EvalError::StepLimit { .. }) => return Err(err),
            Err(err) => {
                failure = Some(err);
                None
            }
        };
        let Some(found) = found.filter(|one| one.off.is_finite()) else {
            last = None;
            continue;
        };
        size = size.max(found.size);
        if found.off == 0.0 {
            brackets.push((share, share, 0.0));
            last = None;
            continue;
        }
        if let Some((before, off)) = last
            && off.signum() != found.off.signum()
        {
            brackets.push((before, share, off));
        }
        last = Some((share, found.off));
    }
    let mut roots = Vec::new();
    for (mut low, mut high, off) in brackets {
        for _ in 0..ROUNDS {
            let middle = f64::midpoint(low, high);
            if middle <= low || middle >= high {
                break;
            }
            let here = gaps(evaluator, scope, open, &[middle], &[eq])?
                .first()
                .map_or(f64::NAN, |one| one.off);
            if here == 0.0 {
                low = middle;
                high = middle;
            } else if here.signum() == off.signum() {
                low = middle;
            } else {
                high = middle;
            }
        }
        let best = [low, high]
            .into_iter()
            .filter_map(|share| {
                let found = gaps(evaluator, scope, open, &[share], &[eq]).ok()?;
                found.first().map(|one| (share, one.off.abs()))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((share, off)) = best
            && off <= CLOSE * size
            && (share < 1.0 || open.first().is_some_and(|one| one.closed))
        {
            roots.push(share);
        }
    }
    match (roots.as_slice(), failure) {
        ([root], _) => Ok(*root),
        ([], Some(err)) if size == 0.0 => Err(err),
        ([], _) => Err(stuck(scope, name, "no value in its range meets the equation")),
        (many, _) => Err(stuck(
            scope,
            name,
            format!("{} values in its range meet the equation, narrow the range", many.len()),
        )),
    }
}

fn together(
    evaluator: &mut Evaluator,
    scope: &Scope,
    open: &[Open],
    eqs: &[&Equation<'_>],
) -> Result<Vec<f64>, EvalError> {
    let count = open.len();
    let mut shares = vec![0.5; count];
    let mut sizes = vec![0.0_f64; count];
    for _ in 0..ROUNDS {
        let here = gaps(evaluator, scope, open, &shares, eqs)?;
        for (size, one) in sizes.iter_mut().zip(&here) {
            *size = size.max(one.size);
        }
        if here
            .iter()
            .zip(&sizes)
            .all(|(one, size)| one.off.abs() <= CLOSE * 1e-3 * size)
        {
            return Ok(shares);
        }
        let mut columns = Vec::with_capacity(count);
        for at in 0..count {
            let mut moved = shares.clone();
            let mut step = NUDGE;
            if let Some(share) = moved.get_mut(at) {
                if *share + NUDGE > 1.0 {
                    step = -NUDGE;
                }
                *share += step;
            }
            let there = gaps(evaluator, scope, open, &moved, eqs)?;
            columns.push(
                there
                    .iter()
                    .zip(&here)
                    .map(|(far, near)| (far.off - near.off) / step)
                    .collect::<Vec<f64>>(),
            );
        }
        let mut slopes = Vec::with_capacity(count.saturating_mul(count));
        for (row, size) in sizes.iter().enumerate() {
            for column in &columns {
                slopes.push(column.get(row).copied().unwrap_or_default() / size.max(f64::MIN_POSITIVE));
            }
        }
        let mut wanted: Vec<f64> = here
            .iter()
            .zip(&sizes)
            .map(|(one, size)| -one.off / size.max(f64::MIN_POSITIVE))
            .collect();
        let Ok(steps) = solve_linear_system(count, &mut slopes, &mut wanted) else {
            break;
        };
        for (share, step) in shares.iter_mut().zip(steps) {
            *share = (*share + step.clamp(-0.5, 0.5)).clamp(0.0, 1.0);
        }
    }
    let here = gaps(evaluator, scope, open, &shares, eqs)?;
    if here
        .iter()
        .zip(&sizes)
        .all(|(one, size)| one.off.abs() <= CLOSE * size)
    {
        return Ok(shares);
    }
    let names: Vec<&str> = open.iter().map(|one| one.name.as_str()).collect();
    Err(stuck(
        scope,
        &names.join(", "),
        "no values in the ranges meet the equations together",
    ))
}

pub(crate) fn settle(
    evaluator: &mut Evaluator,
    scope: &mut Scope,
    rules: &[&Expr],
) -> Result<BTreeSet<usize>, EvalError> {
    let mut used = BTreeSet::new();
    let mut open = Vec::new();
    for (name, unknown) in scope.unknowns.clone() {
        open.push(opened(evaluator, scope, &name, &unknown)?);
    }
    let all: Vec<Equation<'_>> = rules
        .iter()
        .enumerate()
        .filter_map(|(at, rule)| sides(rule).map(|(lhs, rhs)| Equation { at, lhs, rhs }))
        .collect();
    while !open.is_empty() {
        let mut named: Vec<(&Equation<'_>, Vec<String>)> = Vec::new();
        for eq in all.iter().filter(|eq| !used.contains(&eq.at)) {
            let names: Vec<String> = open
                .iter()
                .filter(|one| names_it(evaluator, scope, &open, &one.name, eq))
                .map(|one| one.name.clone())
                .collect();
            if !names.is_empty() {
                named.push((eq, names));
            }
        }
        if let Some(lonely) = open
            .iter()
            .find(|one| !named.iter().any(|(_, names)| names.contains(&one.name)))
        {
            return Err(stuck(scope, &lonely.name, "no `require a == b` names it"));
        }
        let alone = named
            .iter()
            .find_map(|(eq, names)| match names.as_slice() {
                [name] => open
                    .iter()
                    .position(|one| one.name == *name)
                    .map(|at| (*eq, at)),
                _ => None,
            });
        if let Some((eq, at)) = alone {
            let one = open.remove(at);
            let share = one_root(evaluator, scope, &one, eq)?;
            place(scope, &one, one.at(share))?;
            let _ = used.insert(eq.at);
            continue;
        }
        if named.len() != open.len() {
            let names: Vec<&str> = open.iter().map(|one| one.name.as_str()).collect();
            return Err(stuck(
                scope,
                &names.join(", "),
                format!("{} equations for {} unknowns", named.len(), open.len()),
            ));
        }
        let eqs: Vec<&Equation<'_>> = named.iter().map(|(eq, _)| *eq).collect();
        let shares = together(evaluator, scope, &open, &eqs)?;
        for (one, share) in open.iter().zip(shares) {
            place(scope, one, one.at(share))?;
        }
        used.extend(eqs.iter().map(|eq| eq.at));
        open.clear();
    }
    Ok(used)
}
