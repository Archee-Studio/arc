use arc_syntax::{Expr, ExprKind, Field, Member, Name, Path, Report, Span};

use super::expr::{Env, Reach, run};
use super::sugar::{AbsentMode, Outcome};
use super::{Engine, Found, Halt, Scope};
use crate::library::Of;
use crate::value::{Value, Wrong};

#[derive(Clone)]
pub(super) enum ConstState {
    Busy,
    Done(Value),
    Failed,
}

struct TopLevel<'e, 'a> {
    engine: &'e Engine<'a>,
    file: usize,
}

impl Reach for TopLevel<'_, '_> {
    type Stop = Halt;

    fn path(&self, env: &Env, path: &Path) -> Found<Outcome> {
        let Some((first, rest)) = path.names.split_first() else {
            return Err(Halt);
        };
        if let Some(local) = env
            .locals
            .iter()
            .rev()
            .find(|(k, _)| k == &first.text)
            .map(|(_, v)| v.clone())
        {
            let mut cur = local;
            for name in rest {
                let val = cur
                    .into_value(name.span)
                    .map_err(|(span, wrong)| self.wrong(span, wrong))?;
                cur = self.step_field(&val, name)?;
            }
            return Ok(cur);
        }
        if rest.is_empty() && first.text == "pi" {
            return Ok(Outcome::Val(Value::Number(crate::value::Quantity::plain(
                std::f64::consts::PI,
            ))));
        }
        let (mut cur, tail) =
            if let Some((out, skip)) = self.engine.resolve_enum_path(self.file, first, path)? {
                (out, rest.get(skip..).unwrap_or(&[]))
            } else if let Some(target) = self.engine.library.find_const(self.file, &first.text) {
                (
                    Outcome::Val(self.engine.eval_const(target, self.file, first.span)?),
                    rest,
                )
            } else if let Some((second, after)) = rest.split_first()
                && let Some(target) = self
                    .engine
                    .library
                    .find_const(self.file, &format!("{}.{}", first.text, second.text))
            {
                (
                    Outcome::Val(self.engine.eval_const(
                        target,
                        self.file,
                        first.span.to(second.span),
                    )?),
                    after,
                )
            } else {
                return self.engine.fail(
                    self.file,
                    first.span,
                    format!("there is no constant `{}` here", first.text),
                    "define it at the top of the file with `let` or import it with `use`",
                );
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
        match value {
            Value::Record(_) => match value.field(&name.text) {
                Some(found) => Ok(Outcome::Val(found.clone())),
                None => self.engine.fail(
                    self.file,
                    name.span,
                    format!("this record has no `{}`", name.text),
                    "check the field name",
                ),
            },
            _ => self.engine.fail(
                self.file,
                name.span,
                format!("a {} has nothing called `{}`", value.what(), name.text),
                "remove the dot",
            ),
        }
    }

    fn table(&self, name: &str) -> Result<(String, String), Wrong> {
        self.engine.library.table(self.file, name)
    }

    fn wrong(&self, span: Span, wrong: Wrong) -> Halt {
        self.engine
            .fail::<()>(self.file, span, wrong.message, wrong.fix)
            .err()
            .unwrap_or(Halt)
    }

    fn hole(&self, span: Span) -> Halt {
        self.engine
            .fail::<()>(
                self.file,
                span,
                "a value is missing here",
                "write the constant value",
            )
            .err()
            .unwrap_or(Halt)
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

    fn check_match(&self, arms: &[arc_syntax::MatchArm], span: Span) -> Found<()> {
        self.engine
            .check_match_exhaustiveness(self.file, arms, span)
    }
}

impl<'a> Engine<'a> {
    pub(super) fn eval_const(
        &self,
        target: (usize, usize),
        from: usize,
        span: Span,
    ) -> Found<Value> {
        if let Some(state) = self.consts.borrow().get(&target).cloned() {
            match state {
                ConstState::Done(value) => return Ok(value),
                ConstState::Failed => return Err(Halt),
                ConstState::Busy => {
                    let name = self
                        .library
                        .file_const(target)
                        .map_or("constant", |c| c.field.name.text.as_str());
                    let report = Report::new(
                        &self.source(from),
                        span,
                        format!("constant `{name}` goes round in a circle"),
                        "give one of the constants its own value",
                    )
                    .with_code("E0304");
                    return self.push_report(report);
                }
            }
        }
        let Some(decl) = self.library.file_const(target) else {
            return Err(Halt);
        };
        if decl.sealed {
            self.reject_sealed_swap(target.0, &decl.field)?;
        }
        self.consts.borrow_mut().insert(target, ConstState::Busy);
        let top = TopLevel {
            engine: self,
            file: target.0,
        };
        let env = Env::default();
        let result = run(&top, &env, &decl.field.value).and_then(|out| {
            out.into_value(decl.field.value.span)
                .map_err(|(sp, wrong)| {
                    self.fail::<()>(target.0, sp, wrong.message, wrong.fix)
                        .err()
                        .unwrap_or(Halt)
                })
        });
        let state = match &result {
            Ok(value) => ConstState::Done(value.clone()),
            Err(_) => ConstState::Failed,
        };
        self.consts.borrow_mut().insert(target, state);
        result
    }

    pub(super) fn resolve_const_path(
        &self,
        file: usize,
        first: &Name,
        path: &Path,
    ) -> Found<Option<(Outcome, usize)>> {
        if let Some(found) = self.resolve_enum_path(file, first, path)? {
            return Ok(Some(found));
        }
        if let Some(target) = self.library.find_const(file, &first.text) {
            let val = self.eval_const(target, file, first.span)?;
            return Ok(Some((Outcome::Val(val), 0)));
        }
        if let Some(second) = path.names.get(1)
            && let Some(target) = self
                .library
                .find_const(file, &format!("{}.{}", first.text, second.text))
        {
            let val = self.eval_const(target, file, first.span.to(second.span))?;
            return Ok(Some((Outcome::Val(val), 1)));
        }
        Ok(None)
    }

    pub(super) fn reject_sealed_override(
        &self,
        file: usize,
        part_name: &str,
        field: &Field,
    ) -> Found<()> {
        let report = Report::new(
            &self.source(file),
            field.name.span,
            format!(
                "`{}` is sealed in `{part_name}` and cannot be overridden",
                field.name.text
            ),
            "remove this override, or change `seal` to `in` if it should vary",
        )
        .with_code("E0307");
        self.push_report(report)
    }

    pub(super) fn reject_sealed_swap(&self, file: usize, field: &Field) -> Found<()> {
        if self.ask.swaps.is_empty() {
            return Ok(());
        }
        let span = field.value.span;
        let hit = self.ask.swaps.iter().any(|(spot, _)| {
            spot.file == file && spot.start >= span.start && spot.start < span.end
        });
        if hit {
            let report = Report::new(
                &self.source(file),
                span,
                format!(
                    "`{}` is sealed and cannot be modified by swaps",
                    field.name.text
                ),
                "remove this variable from optimization swaps, or change `seal` to `in`",
            )
            .with_code("E0307");
            return self.push_report(report);
        }
        Ok(())
    }

    pub(super) fn eval_seal_member(
        &self,
        id: usize,
        scope: &Scope<'a>,
        field: &'a Field,
    ) -> Found<Outcome> {
        self.reject_sealed_swap(scope.file, field)?;
        if let ExprKind::HolePick { domain } = &field.value.kind {
            return self
                .solve_hole(id, scope, &field.name, domain)
                .map(Outcome::Val);
        }
        self.eval_outcome(id, scope.file, &field.value)
    }

    pub(super) fn eval_let_member(
        &self,
        id: usize,
        scope: &Scope<'a>,
        field: &'a Field,
    ) -> Found<Outcome> {
        if let ExprKind::HolePick { domain } = &field.value.kind {
            return self
                .solve_hole(id, scope, &field.name, domain)
                .map(Outcome::Val);
        }
        if matches!(
            field.value.kind,
            ExprKind::Record { of: Some(_), .. } | ExprKind::Spread { of: Some(_), .. }
        ) {
            return self.set_outcome(id, scope, field);
        }
        self.eval_outcome(id, scope.file, &field.value)
    }

    pub(super) fn is_sealed_member(&self, target: Of, name: &str) -> bool {
        let Of::Part(file, part) = target else {
            return false;
        };
        self.library.part((file, part)).is_some_and(|p| {
            p.members
                .iter()
                .any(|m| matches!(m, Member::Seal(f) if f.name.text == name))
        })
    }

    pub(super) fn part_label(&self, target: Of) -> &str {
        match target {
            Of::Solid(kind) => kind.name,
            Of::Part(file, part) => self
                .library
                .part((file, part))
                .map_or("part", |p| p.name.text.as_str()),
        }
    }

    pub(super) fn expr_is_hole_pick(expr: &Expr) -> bool {
        matches!(expr.kind, ExprKind::HolePick { .. })
    }

    pub(crate) fn step(&self, id: usize, file: usize, value: &Value, name: &Name) -> Found<Value> {
        match value {
            Value::Thing { id, .. } => {
                let mut value = self.get(*id, name, file)?;
                if let Value::Number(quantity) = &mut value
                    && quantity
                        .fit
                        .as_deref()
                        .and_then(super::parse_tol_fit)
                        .is_none()
                {
                    quantity.fit = None;
                }
                Ok(value)
            }
            Value::Record(fields) => match value.field(&name.text) {
                Some(found) => Ok(found.clone()),
                None => self.lacks(id, (file, name), fields),
            },
            _ => {
                let message = format!("a {} has nothing called `{}`", value.what(), name.text);
                self.fail(file, name.span, message, "remove the dot")
            }
        }
    }
}
