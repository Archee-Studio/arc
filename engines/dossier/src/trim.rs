use arc_design::{Node, Value};
use arc_syntax::{Expr, ExprKind, Op, Path, Source, expression};

use super::graph::Graph;
use super::sum::sum;

const GUARD: f64 = 0.001;

pub(super) fn parsed(text: &str) -> Option<Expr> {
    expression(&Source::new("", text)).0
}

struct Trim<'g, 'd> {
    graph: &'g Graph<'d>,
    scope: &'d Node,
}

impl Trim<'_, '_> {
    fn idle(&self, path: &Path, wanted: f64) -> bool {
        let Some((place, _)) = self.graph.find(self.scope, path) else {
            return false;
        };
        let fact = place.fact;
        let unset = fact.input && fact.file.starts_with("std/") && wanted == 0.0;
        let value = self.graph.value(self.scope, path).and_then(Value::number);
        let held = value.is_some_and(|value| {
            let plain = wanted == 0.0 || value.dims == [0; 5];
            plain && value.base.total_cmp(&wanted).is_eq()
        });
        held && (fact.hidden || unset)
    }

    fn nil(&self, expr: &Expr) -> bool {
        match &expr.kind {
            ExprKind::Number { value, .. } => value.abs() == 0.0,
            ExprKind::Path(path) => self.idle(path, 0.0),
            ExprKind::Negate(one) => self.nil(one),
            ExprKind::Binary(Op::Mul, a, b) => self.nil(a) || self.nil(b),
            ExprKind::Binary(Op::Div | Op::Power, a, _) => self.nil(a),
            ExprKind::Binary(Op::Add | Op::Sub, a, b) => self.nil(a) && self.nil(b),
            ExprKind::Call { name, args } => match (name.text.as_str(), args.as_slice()) {
                ("sqrt" | "abs", [one]) => self.nil(one),
                _ => false,
            },
            _ => false,
        }
    }

    fn one(&self, expr: &Expr) -> bool {
        match &expr.kind {
            ExprKind::Path(path) => self.idle(path, 1.0),
            ExprKind::Number { value, unit, .. } => unit.is_none() && value.total_cmp(&1.0).is_eq(),
            _ => false,
        }
    }

    fn pair(&self, op: Op, a: &Expr, b: &Expr, whole: &Expr) -> Expr {
        let (a, b) = (self.live(a), self.live(b));
        let (none_a, none_b) = (self.nil(&a), self.nil(&b));
        match op {
            Op::Add if none_a && !none_b => return b,
            Op::Sub if none_a && !none_b => {
                return Expr {
                    kind: ExprKind::Negate(Box::new(b)),
                    ..whole.clone()
                };
            }
            Op::Add | Op::Sub if none_b => return a,
            Op::Mul if self.one(&a) => return b,
            Op::Mul | Op::Div if self.one(&b) => return a,
            _ => {}
        }
        Expr {
            kind: ExprKind::Binary(op, Box::new(a), Box::new(b)),
            ..whole.clone()
        }
    }

    fn unguard(&self, args: &mut Vec<Expr>) {
        let base = |one: &Expr| {
            let value = sum(self.graph, self.scope, one)?;
            value.number().map(|number| number.base)
        };
        let bases: Vec<Option<f64>> = args.iter().map(base).collect();
        let largest = bases.iter().flatten().copied().fold(f64::MIN, f64::max);
        let known = bases.iter().all(Option::is_some);
        args.retain(|one| {
            let guard = match &one.kind {
                ExprKind::Number { value, .. } => *value > 0.0 && *value <= GUARD,
                _ => false,
            };
            !(guard && known && base(one).is_some_and(|own| own < largest))
        });
    }

    fn live(&self, expr: &Expr) -> Expr {
        let kind = match &expr.kind {
            ExprKind::Binary(op, a, b) => return self.pair(*op, a, b, expr),
            ExprKind::Call { name, args } => {
                if let ("if", [test, yes, no]) = (name.text.as_str(), args.as_slice())
                    && let Some(flag) =
                        sum(self.graph, self.scope, test).and_then(|value| value.flag())
                {
                    return self.live(if flag { yes } else { no });
                }
                let mut args: Vec<Expr> = args.iter().map(|one| self.live(one)).collect();
                if name.text == "max" && args.len() > 1 && args.iter().any(|one| !self.nil(one)) {
                    args.retain(|one| !self.nil(one));
                }
                if name.text == "max" {
                    self.unguard(&mut args);
                }
                if let (true, [one]) = (name.text == "max", args.as_slice()) {
                    return one.clone();
                }
                ExprKind::Call {
                    name: name.clone(),
                    args,
                }
            }
            ExprKind::Negate(one) => ExprKind::Negate(Box::new(self.live(one))),
            _ => return expr.clone(),
        };
        Expr {
            kind,
            ..expr.clone()
        }
    }
}

pub(super) fn trimmed<'d>(graph: &Graph<'d>, scope: &'d Node, expr: &Expr) -> Expr {
    Trim { graph, scope }.live(expr)
}

pub(super) fn live<'d>(graph: &Graph<'d>, scope: &'d Node, text: &str) -> Option<Expr> {
    let trim = Trim { graph, scope };
    match graph.tree(text) {
        Some(expr) => Some(trim.live(expr)),
        None => Some(trim.live(&parsed(text)?)),
    }
}

pub(super) fn nil<'d>(graph: &Graph<'d>, scope: &'d Node, expr: &Expr) -> bool {
    Trim { graph, scope }.nil(expr)
}

#[cfg(test)]
#[path = "trim.test.rs"]
mod tests;
