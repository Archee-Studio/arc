use arc_syntax::{Expr, ExprKind, Name, Op, Path, Report, Source, Span, nearest};

use super::flow::{run_comp, run_match, run_spread};
use super::sugar::{
    AbsentMode, ApproxMode, Bound, Outcome, TolKind, eval_approx, eval_at, eval_convert, eval_in,
    eval_range, eval_tolerance,
};
use super::{Engine, Found, Names};
use crate::call::call;
use crate::value::{Quantity, Value, Wrong, combine};

type Free<T> = Result<T, (Span, Wrong)>;

#[derive(Default)]
pub(super) struct Env {
    pub(super) locals: Vec<(String, Outcome)>,
    withs: Vec<Value>,
}

impl Env {
    fn lookup_local(&self, name: &str) -> Option<Outcome> {
        self.locals
            .iter()
            .rev()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.clone())
    }
}

pub(super) trait Reach {
    type Stop;
    fn path(&self, env: &Env, path: &Path) -> Result<Outcome, Self::Stop>;
    fn step_field(&self, value: &Value, name: &Name) -> Result<Outcome, Self::Stop>;
    fn wrong(&self, span: Span, wrong: Wrong) -> Self::Stop;
    fn hole(&self, span: Span) -> Self::Stop;
    fn swap_quiet(&self, mode: AbsentMode) -> AbsentMode;
    fn deeper(
        &self,
        span: Span,
        work: impl FnOnce() -> Result<Outcome, Self::Stop>,
    ) -> Result<Outcome, Self::Stop>;
}

struct Inside<'e, 'a> {
    engine: &'e Engine<'a>,
    scope: usize,
    file: usize,
}

pub(super) struct Outside<'n> {
    pub(super) names: Names<'n>,
}

impl Reach for Inside<'_, '_> {
    type Stop = super::Halt;

    fn path(&self, env: &Env, path: &Path) -> Found<Outcome> {
        let Some((first, rest)) = path.names.split_first() else {
            return Err(super::Halt);
        };
        if let Some(seat) = self
            .engine
            .seats
            .borrow()
            .get(&(self.scope, path.span.start))
        {
            return Ok(Outcome::Val(seat.clone()));
        }
        let (mut cur, tail) = if let Some(local) = env.lookup_local(&first.text) {
            (local, rest)
        } else if let Some(found) = self.lookup_with(env, first)? {
            (found, rest)
        } else {
            let (out, skip) = self
                .engine
                .path_outcome(self.scope, self.file, first, path)?;
            (out, rest.get(skip..).unwrap_or(&[]))
        };
        for name in tail {
            let val = cur
                .into_value(name.span)
                .map_err(|(span, wrong)| self.wrong(span, wrong))?;
            cur = self.step_field(&val, name)?;
        }
        Ok(cur)
    }

    fn step_field(&self, value: &Value, name: &Name) -> Found<Outcome> {
        if self.engine.quiet_absent.get()
            && let Value::Record(_) = value
            && value.field(&name.text).is_none()
        {
            return Ok(Outcome::Absent);
        }
        self.engine
            .step(self.scope, self.file, value, name)
            .map(Outcome::Val)
    }

    fn wrong(&self, span: Span, wrong: Wrong) -> super::Halt {
        self.engine
            .fail::<()>(self.file, span, wrong.message, wrong.fix)
            .err()
            .unwrap_or(super::Halt)
    }

    fn hole(&self, _: Span) -> super::Halt {
        super::Halt
    }

    fn swap_quiet(&self, mode: AbsentMode) -> AbsentMode {
        let prev = self
            .engine
            .quiet_absent
            .replace(matches!(mode, AbsentMode::Quiet));
        if prev {
            AbsentMode::Quiet
        } else {
            AbsentMode::Fail
        }
    }

    fn deeper(&self, span: Span, work: impl FnOnce() -> Found<Outcome>) -> Found<Outcome> {
        self.engine.deeper(1, (self.file, span), work)
    }
}

impl Inside<'_, '_> {
    fn lookup_with(&self, env: &Env, name: &Name) -> Found<Option<Outcome>> {
        for holder in env.withs.iter().rev() {
            match holder {
                Value::Record(_) => {
                    if let Some(found) = holder.field(&name.text) {
                        return Ok(Some(Outcome::Val(found.clone())));
                    }
                }
                Value::Thing { id, .. } => {
                    if let Ok(scope) = self.engine.scope(*id)
                        && self.engine.has(&scope, &name.text)
                    {
                        let mut val = self.engine.get(*id, name, self.file)?;
                        if let Value::Number(quantity) = &mut val {
                            quantity.fit = None;
                        }
                        return Ok(Some(Outcome::Val(val)));
                    }
                }
                _ => {}
            }
        }
        Ok(None)
    }
}

impl Reach for Outside<'_> {
    type Stop = (Span, Wrong);

    fn path(&self, env: &Env, path: &Path) -> Free<Outcome> {
        let Some((first, rest)) = path.names.split_first() else {
            return Err((path.span, Wrong::new("empty path", "write a name")));
        };
        if let Some(local) = env.lookup_local(&first.text) {
            let mut cur = local;
            for name in rest {
                let val = cur.into_value(name.span)?;
                cur = self.step_field(&val, name)?;
            }
            return Ok(cur);
        }
        for holder in env.withs.iter().rev() {
            if let Some(found) = holder.field(&first.text) {
                let mut cur = Outcome::Val(found.clone());
                for name in rest {
                    let val = cur.into_value(name.span)?;
                    cur = self.step_field(&val, name)?;
                }
                return Ok(cur);
            }
        }
        let text = path.text();
        if text == "pi" {
            return Ok(Outcome::Val(pi()));
        }
        (self.names)(&text).map(Outcome::Val).ok_or_else(|| {
            let wrong = Wrong::new(
                format!("there is no `{text}` here"),
                "run `arc read FILE` to see every name and value",
            );
            (path.span, wrong)
        })
    }

    fn step_field(&self, value: &Value, name: &Name) -> Free<Outcome> {
        match value {
            Value::Record(_) => match value.field(&name.text) {
                Some(found) => Ok(Outcome::Val(found.clone())),
                None => Err((
                    name.span,
                    Wrong::new(
                        format!("record has no `{}`", name.text),
                        "check the field name",
                    ),
                )),
            },
            _ => Err((
                name.span,
                Wrong::new(
                    format!("a {} has nothing called `{}`", value.what(), name.text),
                    "remove the dot",
                ),
            )),
        }
    }

    fn wrong(&self, span: Span, wrong: Wrong) -> (Span, Wrong) {
        (span, wrong)
    }

    fn hole(&self, span: Span) -> (Span, Wrong) {
        let wrong = Wrong::new("a value is missing here", "write the value");
        (span, wrong)
    }

    fn swap_quiet(&self, _: AbsentMode) -> AbsentMode {
        AbsentMode::Fail
    }

    fn deeper(&self, _: Span, work: impl FnOnce() -> Free<Outcome>) -> Free<Outcome> {
        work()
    }
}

const fn pi() -> Value {
    Value::Number(Quantity::plain(std::f64::consts::PI))
}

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
    reach.deeper(expr.span, || work(reach, env, expr))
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
        ExprKind::Call { name, args } => {
            if let ("if", [test, yes, no]) = (name.text.as_str(), args.as_slice())
                && let Value::Flag(flag) = run_val(reach, env, test)?
            {
                return run(reach, env, if flag { yes } else { no });
            }
            if let ("at", [list_expr, idx_expr]) = (name.text.as_str(), args.as_slice()) {
                let list = run_val(reach, env, list_expr)?;
                let idx = run_val(reach, env, idx_expr)?;
                return eval_at(&list, &idx)
                    .map(Outcome::Val)
                    .map_err(|wrong| reach.wrong(expr.span, wrong));
            }
            let args = args
                .iter()
                .map(|arg| run_val(reach, env, arg))
                .collect::<Result<Vec<_>, _>>()?;
            call(&name.text, &args)
                .map(Outcome::Val)
                .map_err(|wrong| reach.wrong(expr.span, wrong))
        }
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
            let (left, right) = (run_val(reach, env, a)?, run_val(reach, env, b)?);
            combine(*op, &left, &right)
                .map(Outcome::Val)
                .map_err(|wrong| reach.wrong(expr.span, wrong))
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
        let value = out.into_value(expr.span).map_err(|(span, wrong)| {
            self.fail::<()>(file, span, wrong.message, wrong.fix)
                .err()
                .unwrap_or(super::Halt)
        })?;
        Ok(if self.ask.swaps.is_empty() {
            value
        } else {
            self.swapped(file, expr, value)
        })
    }

    pub(crate) fn eval_outcome(&self, scope: usize, file: usize, expr: &Expr) -> Found<Outcome> {
        let inside = Inside {
            engine: self,
            scope,
            file,
        };
        let env = Env::default();
        run(&inside, &env, expr)
    }

    fn path_outcome(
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

#[expect(
    clippy::result_large_err,
    reason = "arc_syntax::Report carries diagnostic code and provenance chain"
)]
pub fn evaluate(expr: &Expr, source: &Source, names: Names<'_>) -> Result<Value, Report> {
    free(expr, names).map_err(|(span, wrong)| Report::new(source, span, wrong.message, wrong.fix))
}
