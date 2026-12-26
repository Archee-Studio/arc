use std::cmp::Ordering;

use arc_design::{Node, Quantity, Value};
use arc_syntax::{Dims, Expr, ExprKind, Op};

use super::graph::Graph;

const HALF: [i16; 2] = [1, 2];

fn number(base: f64, dims: Dims) -> Value {
    Value::Number(Quantity {
        dims,
        ..Quantity::plain(base)
    })
}

fn joined(a: Dims, b: Dims, sign: i16) -> Dims {
    let mut out = a;
    for (out, b) in out.iter_mut().zip(b) {
        *out += sign * b;
    }
    out
}

fn raised(dims: Dims, [over, under]: [i16; 2]) -> Dims {
    dims.map(|one| one * over / under)
}

fn worked(op: Op, a: &Value, b: &Value) -> Option<Value> {
    let flags = || Some((a.flag()?, b.flag()?));
    match op {
        Op::Or => return flags().map(|(a, b)| Value::Flag(a || b)),
        Op::And => return flags().map(|(a, b)| Value::Flag(a && b)),
        _ => {}
    }
    if let (Some(a), Some(b)) = (a.text(), b.text()) {
        return match op {
            Op::Equal => Some(Value::Flag(a == b)),
            Op::Differ => Some(Value::Flag(a != b)),
            _ => None,
        };
    }
    let (a, b) = (a.number()?, b.number()?);
    let (x, y) = (a.base, b.base);
    Some(match op {
        Op::Add => number(x + y, a.dims),
        Op::Sub => number(x - y, a.dims),
        Op::Mul => number(x * y, joined(a.dims, b.dims, 1)),
        Op::Div => number(x / y, joined(a.dims, b.dims, -1)),
        Op::Power if y.fract() == 0.0 && y.abs() < 9.0 => {
            let times = (0_i16..9).find(|times| f64::from(*times) >= y.abs())?;
            let sign = if y < 0.0 { -1 } else { 1 };
            number(x.powf(y), raised(a.dims, [sign * times, 1]))
        }
        Op::Power if a.dims == [0; 5] => number(x.powf(y), a.dims),
        Op::Less => Value::Flag(x < y),
        Op::AtMost => Value::Flag(x <= y),
        Op::More => Value::Flag(x > y),
        Op::AtLeast => Value::Flag(x >= y),
        Op::Equal => Value::Flag(x.partial_cmp(&y).is_some_and(Ordering::is_eq)),
        Op::Differ => Value::Flag(!x.partial_cmp(&y).is_some_and(Ordering::is_eq)),
        _ => return None,
    })
}

pub(super) fn sum<'d>(graph: &Graph<'d>, node: &'d Node, expr: &Expr) -> Option<Value> {
    let next = |expr: &Expr| sum(graph, node, expr);
    match &expr.kind {
        ExprKind::Number { value, unit, .. } => Some(match unit {
            Some(unit) => number(value * unit.factor, unit.dims),
            None => Value::Number(Quantity::plain(*value)),
        }),
        ExprKind::Text(text) => Some(Value::Text(text.clone())),
        ExprKind::Flag(flag) => Some(Value::Flag(*flag)),
        ExprKind::Path(path) => graph.value(node, path).cloned(),
        ExprKind::Negate(inner) => {
            let inner = next(inner)?;
            let inner = inner.number()?;
            Some(number(-inner.base, inner.dims))
        }
        ExprKind::Not(inner) => Some(Value::Flag(!next(inner)?.flag()?)),
        ExprKind::Binary(op, a, b) => worked(*op, &next(a)?, &next(b)?),
        ExprKind::Call { name, args } => match (name.text.as_str(), args.as_slice()) {
            ("if", [test, yes, no]) => next(if next(test)?.flag()? { yes } else { no }),
            ("abs", [one]) => {
                let one = next(one)?;
                let one = one.number()?;
                Some(number(one.base.abs(), one.dims))
            }
            ("sqrt", [one]) => {
                let one = next(one)?;
                let one = one.number()?;
                Some(number(one.base.sqrt(), raised(one.dims, HALF)))
            }
            (pick @ ("max" | "min"), args) => {
                let all: Option<Vec<Value>> = args.iter().map(next).collect();
                let all = all?;
                let numbers = all.iter().filter_map(Value::number);
                let order = |a: &&Quantity, b: &&Quantity| a.base.total_cmp(&b.base);
                let found = if pick == "max" {
                    numbers.max_by(order)
                } else {
                    numbers.min_by(order)
                };
                found.map(|found| Value::Number(found.clone()))
            }
            _ => None,
        },
        _ => None,
    }
}
