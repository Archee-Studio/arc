use std::collections::BTreeMap;

use arc_kernel::units::{Dims, Quantity};

use crate::eval::engine::expr::Evaluator;
use crate::eval::env::{EvalConfig, Scope};
use crate::eval::error::EvalError;
use crate::eval::program::Program;
use crate::eval::value::{FeaAnswer, Value};
use crate::syntax::{Expr, Stmt, TestDecl, TestParam, TypeExpr, format_expr};

const CASES: u32 = 24;

enum Pool {
    Choice(Vec<Value>),
    Whole(f64, f64),
    Span(f64, f64, Dims),
}

struct Dice(u64);

impl Dice {
    fn roll(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let bits = u32::try_from(self.0 >> 32).unwrap_or_default();
        f64::from(bits) / f64::from(u32::MAX)
    }
}

fn type_name(ty: &TypeExpr) -> Option<&str> {
    match ty {
        TypeExpr::Path { path, .. } => path.segments.last().map(String::as_str),
        _ => None,
    }
}

fn pool(ev: &mut Evaluator, scope: &mut Scope, param: &TestParam) -> Result<Pool, String> {
    let name = type_name(&param.ty).unwrap_or_default();
    let Some(domain) = &param.domain else {
        if name == "Bool" {
            return Ok(Pool::Choice(vec![Value::Bool(true), Value::Bool(false)]));
        }
        return ev.variants_of(name).map(Pool::Choice).ok_or_else(|| {
            format!(
                "`{}` needs a range, as in `{}: {name} in low..high`",
                param.name, param.name
            )
        });
    };
    match ev.eval_expr(scope, domain).map_err(|err| err.to_string())? {
        Value::List(items) if !items.is_empty() => Ok(Pool::Choice(items)),
        Value::Range { lo, hi, dims, .. } if matches!(name, "Count" | "Int") => match dims {
            Some(dims) if !dims.is_dimensionless() => {
                Err(format!("the range of `{}` has a unit", param.name))
            }
            _ => Ok(Pool::Whole(lo.ceil(), hi.floor())),
        },
        Value::Range { lo, hi, dims, .. } => {
            Ok(Pool::Span(lo, hi, dims.unwrap_or(Dims::DIMENSIONLESS)))
        }
        other => Err(format!(
            "`{}` needs a range or a list, got {}",
            param.name,
            other.kind_name()
        )),
    }
}

fn pick(pool: &Pool, case: u32, dice: &mut Dice) -> Result<Value, String> {
    let share = match case {
        0 => 0.0,
        1 => 1.0,
        2 => 0.5,
        _ => dice.roll(),
    };
    match pool {
        Pool::Choice(items) => {
            let last = u32::try_from(items.len().saturating_sub(1)).unwrap_or(u32::MAX);
            let want = share * f64::from(last);
            let at = (0..=last)
                .find(|one| f64::from(*one) + 0.5 >= want)
                .and_then(|one| usize::try_from(one).ok())
                .unwrap_or_default();
            items
                .get(at)
                .cloned()
                .ok_or_else(|| "an empty list of values".to_owned())
        }
        Pool::Whole(lo, hi) => format!("{:.0}", (hi - lo).mul_add(share, *lo).round())
            .parse()
            .map(Value::Int)
            .map_err(|err| format!("a range too wide for whole numbers: {err}")),
        Pool::Span(lo, hi, dims) => {
            let base = if case == 1 {
                *hi
            } else {
                (hi - lo).mul_add(share, *lo)
            };
            Quantity::new(base, *dims, false)
                .map(Value::Qty)
                .map_err(|err| err.to_string())
        }
    }
}

fn shown(value: &Value) -> String {
    match value {
        Value::Qty(quantity) => format!("{:?} {}", quantity.base, quantity.dims),
        Value::Int(whole) => whole.to_string(),
        Value::Bool(flag) => flag.to_string(),
        Value::Variant(name) => format!(".{name}"),
        other => format!("{other:?}"),
    }
}

fn verdict(result: Result<Value, EvalError>, last: Option<&Expr>) -> Result<(), String> {
    match result {
        Ok(Value::Bool(true)) => Ok(()),
        Ok(Value::Bool(false)) => Err(last.map_or_else(
            || "a rule is false".to_owned(),
            |expr| format!("false: {}", format_expr(expr)),
        )),
        Ok(other) => Err(format!("expected bool, got {}", other.kind_name())),
        Err(err) => Err(err.to_string()),
    }
}

pub fn run_test(
    program: &Program,
    test: &TestDecl,
    root: &str,
    seed: u64,
    config: EvalConfig,
) -> Result<(), String> {
    run_test_with_fea(program, test, root, seed, config, &BTreeMap::new())
}

pub fn run_test_with_fea(
    program: &Program,
    test: &TestDecl,
    root: &str,
    seed: u64,
    config: EvalConfig,
    fea: &BTreeMap<String, Result<FeaAnswer, String>>,
) -> Result<(), String> {
    let (stmts, tail) = match test.body.split_last() {
        Some((Stmt::Expr { expr, .. }, before)) => (before.to_vec(), Some(expr)),
        _ => (test.body.clone(), None),
    };
    let block = Expr::Block {
        stmts,
        tail: tail.cloned().map(Box::new),
        span: test.span,
    };
    let config = EvalConfig {
        fail_on_invariant: true,
        ..config
    };
    let mut start = Evaluator::of(program.clone(), config);
    start.fea.clone_from(fea);
    let mut pools = Vec::with_capacity(test.params.len());
    for param in &test.params {
        pools.push(pool(&mut start, &mut Scope::root(root.to_owned()), param)?);
    }
    let mut dice = Dice(seed);
    let cases = if pools.is_empty() { 1 } else { CASES };
    for case in 0..cases {
        let mut scope = Scope::root(root.to_owned());
        let mut with = Vec::with_capacity(pools.len());
        for (param, pool) in test.params.iter().zip(&pools) {
            let value = pick(pool, case, &mut dice)?;
            let wants = start.type_fault(&scope, 0, &param.ty, &value).map_err(|err| err.to_string())?;
            if let Some(wants) = wants {
                return Err(format!("the range of `{0}` is too wide: `{0}` {wants}", param.name));
            }
            with.push(format!("{} = {}", param.name, shown(&value)));
            let _ = scope.locals.insert(param.name.clone(), value);
        }
        let mut ev = Evaluator::of(program.clone(), config);
        ev.fea.clone_from(fea);
        verdict(ev.eval_expr(&mut scope, &block), tail).map_err(|why| {
            if with.is_empty() {
                why
            } else {
                format!("{why}, with {}", with.join(", "))
            }
        })?;
    }
    Ok(())
}
