use arc_syntax::{Expr, ExprKind, Name, Op, Path, nearest};

use super::combinators::eval_call;
use super::flow::{run_comp, run_match, run_spread};
pub(super) use super::reach::{Env, Outside, Reach, call_table};
use super::reach::{Free, Inside, pi};
use super::sugar::{
    AbsentMode, ApproxMode, Bound, Outcome, TolKind, eval_approx, eval_convert, eval_in,
    eval_range, eval_tolerance,
};
use super::{Engine, Found, Names};
use crate::value::{Quantity, Value, Wrong, combine};

pub(super) fn free(expr: &Expr, names: Names<'_>) -> Free<Value> {
    let env = Env::default();
    run_val(&Outside { names }, &env, expr)
}

pub(super) fn flag<R: Reach>(reach: &R, env: &Env, expr: &Expr) -> Result<bool, R::Stop> {
    let value = run_val(reach, env, expr)?;
    value.flag().ok_or_else(|| {
        let wrong = Wrong::new(
            format!("expected true or false, got {}", value.what()),
            "write a test such as a > b",
        );
        reach.wrong(expr.span, wrong)
    })
}

pub(super) fn run_val<R: Reach>(reach: &R, env: &Env, expr: &Expr) -> Result<Value, R::Stop> {
    let out = run(reach, env, expr)?;
    out.into_value(expr.span)
        .map_err(|(span, wrong)| reach.wrong(span, wrong))
}

pub(super) fn run<R: Reach>(reach: &R, env: &Env, expr: &Expr) -> Result<Outcome, R::Stop> {
    stacker::maybe_grow(64 * 1024, 2 * 1024 * 1024, || {
        reach.deeper(expr.span, || work(reach, env, expr))
    })
}

fn work<R: Reach>(reach: &R, env: &Env, expr: &Expr) -> Result<Outcome, R::Stop> {
    match &expr.kind {
        ExprKind::Number { value, unit, fit } => Ok(Outcome::Val(Value::Number(Quantity {
            base: unit.as_ref().map_or(*value, |unit| unit.to_base(*value)),
            dims: unit.as_ref().map_or([0; 5], |unit| unit.dims),
            unit: unit.as_ref().map(|unit| unit.name.clone()),
            fit: fit.clone(),
            worked: false,
        }))),
        ExprKind::Text(text) => Ok(Outcome::Val(Value::Text(text.clone()))),
        ExprKind::None => Ok(Outcome::Absent),
        ExprKind::Hole => Err(reach.hole(expr.span)),
        ExprKind::HolePick { .. } => Err(reach.wrong(
            expr.span,
            Wrong::new(
                "typed hole `? in ...` must be bound to a part member",
                "write `size = ? in [20 mm, 25 mm, 30 mm]` inside a part",
            ),
        )),
        ExprKind::Flag(flag) => Ok(Outcome::Val(Value::Flag(*flag))),
        ExprKind::Path(path) => reach.path(env, path),
        ExprKind::List(items) => items
            .iter()
            .map(|item| run_val(reach, env, item))
            .collect::<Result<_, _>>()
            .map(|list| Outcome::Val(Value::List(list))),
        ExprKind::Record { of: None, fields } => fields
            .iter()
            .map(|field| Ok((field.name.text.clone(), run_val(reach, env, &field.value)?)))
            .collect::<Result<_, _>>()
            .map(|rec| Outcome::Val(Value::Record(rec))),
        ExprKind::Spread { of: None, items } => run_spread(reach, env, items),
        ExprKind::Record { of: Some(of), .. } | ExprKind::Spread { of: Some(of), .. } => {
            let wrong = Wrong::new(
                format!("`{}` needs its own name here", of.text),
                format!("write it on its own line as name = {} {{ ... }}", of.text),
            );
            Err(reach.wrong(of.span, wrong))
        }
        ExprKind::Call { name, args } => eval_call(reach, env, &name.text, args, expr.span),
        ExprKind::Negate(inner) => {
            let minus = Value::Number(Quantity::plain(-1.0));
            let value = run_val(reach, env, inner)?;
            let written = value.number().is_some_and(|number| !number.worked);
            let turned = combine(Op::Mul, &value, &minus);
            match turned.map_err(|wrong| reach.wrong(expr.span, wrong))? {
                Value::Number(number) if written => Ok(Outcome::Val(Value::Number(Quantity {
                    worked: false,
                    ..number
                }))),
                other => Ok(Outcome::Val(other)),
            }
        }
        ExprKind::Not(inner) => {
            flag(reach, env, inner).map(|value| Outcome::Val(Value::Flag(!value)))
        }
        ExprKind::Binary(Op::And, a, b) => Ok(Outcome::Val(Value::Flag(
            flag(reach, env, a)? && flag(reach, env, b)?,
        ))),
        ExprKind::Binary(Op::Or, a, b) => Ok(Outcome::Val(Value::Flag(
            flag(reach, env, a)? || flag(reach, env, b)?,
        ))),
        ExprKind::Binary(op, a, b) => {
            if matches!(&a.kind, ExprKind::Binary(..)) {
                let mut spine = vec![(*op, b.as_ref(), expr.span)];
                let mut left = a.as_ref();
                while let ExprKind::Binary(next, first, second) = &left.kind {
                    spine.push((*next, second.as_ref(), left.span));
                    left = first;
                }
                let mut value = run_val(reach, env, left)?;
                while let Some((op, right, span)) = spine.pop() {
                    let right = run_val(reach, env, right)?;
                    value =
                        combine(op, &value, &right).map_err(|wrong| reach.wrong(span, wrong))?;
                }
                Ok(Outcome::Val(value))
            } else {
                let (left, right) = (run_val(reach, env, a)?, run_val(reach, env, b)?);
                combine(*op, &left, &right)
                    .map(Outcome::Val)
                    .map_err(|wrong| reach.wrong(expr.span, wrong))
            }
        }
        ExprKind::Tolerance {
            nominal,
            upper,
            lower,
            symmetric,
        } => {
            let nom = run_val(reach, env, nominal)?;
            let up = run_val(reach, env, upper)?;
            let lo = if *symmetric {
                up.clone()
            } else {
                run_val(reach, env, lower)?
            };
            let kind = if *symmetric {
                TolKind::Symmetric
            } else {
                TolKind::Asymmetric
            };
            eval_tolerance(&nom, &up, &lo, kind)
                .map(Outcome::Val)
                .map_err(|wrong| reach.wrong(expr.span, wrong))
        }
        ExprKind::Convert { value, unit } => {
            let val = run_val(reach, env, value)?;
            eval_convert(&val, unit)
                .map(Outcome::Val)
                .map_err(|wrong| reach.wrong(expr.span, wrong))
        }
        ExprKind::Range {
            start,
            end,
            inclusive,
        } => {
            let s = match start {
                Some(expr) => Some(run_val(reach, env, expr)?),
                None => None,
            };
            let e = match end {
                Some(expr) => Some(run_val(reach, env, expr)?),
                None => None,
            };
            let bound = if *inclusive {
                Bound::Inclusive
            } else {
                Bound::Exclusive
            };
            eval_range(s.as_ref(), e.as_ref(), bound).map_err(|wrong| reach.wrong(expr.span, wrong))
        }
        ExprKind::In { value, target } => {
            let val = run_val(reach, env, value)?;
            let tgt = run(reach, env, target)?;
            eval_in(&val, &tgt)
                .map(Outcome::Val)
                .map_err(|wrong| reach.wrong(expr.span, wrong))
        }
        ExprKind::Approx {
            left,
            right,
            tol,
            relative,
        } => {
            let l = run_val(reach, env, left)?;
            let r = run_val(reach, env, right)?;
            let t = run_val(reach, env, tol)?;
            let mode = if *relative {
                ApproxMode::Relative
            } else {
                ApproxMode::Absolute
            };
            eval_approx(&l, &r, &t, mode)
                .map(Outcome::Val)
                .map_err(|wrong| reach.wrong(expr.span, wrong))
        }
        ExprKind::Coalesce(left, right) => {
            let prev = reach.swap_quiet(AbsentMode::Quiet);
            let res = run(reach, env, left);
            reach.swap_quiet(prev);
            match res? {
                Outcome::Absent => run(reach, env, right),
                other => Ok(other),
            }
        }
        ExprKind::Comp { body, clauses } => {
            let mut sub_env = Env {
                locals: env.locals.clone(),
                withs: env.withs.clone(),
            };
            let mut out = Vec::new();
            run_comp(reach, &mut sub_env, clauses, body, &mut out)?;
            Ok(Outcome::Val(Value::List(out)))
        }
        ExprKind::Match { value, arms } => run_match(reach, env, value, arms, expr.span),
        ExprKind::With { scope, body } => {
            let holder = run_val(reach, env, scope)?;
            if !matches!(holder, Value::Record(_) | Value::Thing { .. }) {
                return Err(reach.wrong(
                    scope.span,
                    Wrong::new(
                        format!("cannot use `with` on {}", holder.what()),
                        "use `with` on a record or part instance",
                    ),
                ));
            }
            let mut sub_env = Env {
                locals: env.locals.clone(),
                withs: env.withs.clone(),
            };
            sub_env.withs.push(holder);
            run(reach, &sub_env, body)
        }
        ExprKind::Anchor(path) => reach.path(env, path),
        ExprKind::Where { body, bindings } => {
            let mut sub_env = Env {
                locals: env.locals.clone(),
                withs: env.withs.clone(),
            };
            for field in bindings {
                let val = run(reach, &sub_env, &field.value)?;
                sub_env.locals.push((field.name.text.clone(), val));
            }
            run(reach, &sub_env, body)
        }
    }
}

impl Engine<'_> {
    pub(crate) fn eval(&self, scope: usize, file: usize, expr: &Expr) -> Found<Value> {
        let out = self.eval_outcome(scope, file, expr)?;
        out.into_value(expr.span).map_err(|(span, wrong)| {
            self.fail::<()>(file, span, wrong.message, wrong.fix)
                .err()
                .unwrap_or(super::Halt)
        })
    }

    pub(crate) fn eval_outcome(&self, scope: usize, file: usize, expr: &Expr) -> Found<Outcome> {
        let inside = Inside {
            engine: self,
            scope,
            file,
        };
        let env = Env::default();
        let out = run(&inside, &env, expr)?;
        if self.ask.swaps.is_empty() {
            return Ok(out);
        }
        Ok(match out {
            Outcome::Val(value) => Outcome::Val(self.swapped(file, expr, value)),
            other => other,
        })
    }

    pub(super) fn path_outcome(
        &self,
        id: usize,
        file: usize,
        first: &Name,
        path: &Path,
    ) -> Found<(Outcome, usize)> {
        let scope = self.scope(id)?;
        if !self.has(&scope, &first.text) {
            if first.text == "pi" {
                return Ok((Outcome::Val(pi()), 0));
            }
            if let Some(found) = self.resolve_const_path(file, first, path)? {
                return Ok(found);
            }
            return self.missing(id, file, first).map(|v| (Outcome::Val(v), 0));
        }
        let mut out = self.get_outcome(id, first, file)?;
        if let Outcome::Val(Value::Thing { .. }) = &out
            && path.names.len() > 1
        {
            let val = out.into_value(first.span).map_err(|(span, wrong)| {
                self.fail::<()>(file, span, wrong.message, wrong.fix)
                    .err()
                    .unwrap_or(super::Halt)
            })?;
            out = Outcome::Val(val);
        }
        Ok((out, 0))
    }

    fn missing(&self, id: usize, file: usize, name: &Name) -> Found<Value> {
        let scope = self.scope(id)?;
        if self.lost(&scope, &name.text) {
            return Err(super::Halt);
        }
        let message = format!("`{}` has no `{}`", scope.name, name.text);
        if self.library.find(file, &name.text).is_some() {
            let part = &name.text;
            let fix = format!(
                "`{part}` is a part, so make one here first: `my_{part} = {part} {{ }}`, then read `my_{part}.NAME`"
            );
            return self.fail(file, name.span, message, fix);
        }
        let known = self.known(&scope);
        let fix = nearest(&name.text, known.iter().copied()).map_or_else(
            || "name something from this part, or add it as an input with `in`".to_owned(),
            |near| format!("did you mean `{near}`?"),
        );
        self.fail(file, name.span, message, fix)
    }
}
