use arc_syntax::{MatchArm, Name, Path, Span};

use super::sugar::{AbsentMode, Outcome};
use super::{Engine, Found, Halt, Names};
use crate::value::{Quantity, Value, Wrong};

pub(super) type Free<T> = Result<T, (Span, Wrong)>;

#[derive(Default)]
pub(super) struct Env {
    pub(super) locals: Vec<(String, Outcome)>,
    pub(super) withs: Vec<Value>,
}

impl Env {
    pub(super) fn with_local(&self, name: &str, value: Outcome) -> Self {
        let mut locals = self.locals.clone();
        locals.push((name.to_owned(), value));
        Self {
            locals,
            withs: self.withs.clone(),
        }
    }

    pub(super) fn lookup_local(&self, name: &str) -> Option<Outcome> {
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
    fn table(&self, name: &str) -> Result<(String, String), Wrong>;
    fn wrong(&self, span: Span, wrong: Wrong) -> Self::Stop;
    fn hole(&self, span: Span) -> Self::Stop;
    fn swap_quiet(&self, mode: AbsentMode) -> AbsentMode;
    fn deeper(
        &self,
        span: Span,
        work: impl FnOnce() -> Result<Outcome, Self::Stop>,
    ) -> Result<Outcome, Self::Stop>;
    fn check_match(&self, _arms: &[MatchArm], _span: Span) -> Result<(), Self::Stop> {
        Ok(())
    }
}

pub(super) struct Inside<'e, 'a> {
    pub(super) engine: &'e Engine<'a>,
    pub(super) scope: usize,
    pub(super) file: usize,
}

pub(super) struct Outside<'n> {
    pub(super) names: Names<'n>,
}

impl Reach for Inside<'_, '_> {
    type Stop = Halt;

    fn path(&self, env: &Env, path: &Path) -> Found<Outcome> {
        let Some((first, rest)) = path.names.split_first() else {
            return Err(Halt);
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

    fn table(&self, name: &str) -> Result<(String, String), Wrong> {
        self.engine.library.table(self.file, name)
    }

    fn wrong(&self, span: Span, wrong: Wrong) -> Halt {
        self.engine
            .fail::<()>(self.file, span, wrong.message, wrong.fix)
            .err()
            .unwrap_or(Halt)
    }

    fn hole(&self, _: Span) -> Halt {
        Halt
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

    fn check_match(&self, arms: &[MatchArm], span: Span) -> Found<()> {
        self.engine
            .check_match_exhaustiveness(self.file, arms, span)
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

    fn table(&self, name: &str) -> Result<(String, String), Wrong> {
        crate::table::resolve_text(name, None)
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

pub(super) const fn pi() -> Value {
    Value::Number(Quantity::plain(std::f64::consts::PI))
}

pub(super) fn call_table<R: Reach>(reach: &R, name: &str, args: &[Value]) -> Result<Value, Wrong> {
    let [Value::Text(asked)] = args else {
        return Err(Wrong::new(
            format!("`{name}` needs one table name"),
            format!("write {name}(\"name.tsv\")"),
        ));
    };
    let (path, text) = reach.table(asked)?;
    let parsed = crate::table::parse_table_raw(&path, &text)?;
    if name == "table_source" {
        Ok(Value::Text(parsed.source.unwrap_or_default()))
    } else {
        Ok(Value::List(parsed.rows))
    }
}
