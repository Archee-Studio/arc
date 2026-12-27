use arc_syntax::{Expr, Field, Member, Span, kind as dims_of};

use super::expr::{Env, Outside, run_val};
use super::{Engine, Found, Scope};
use crate::value::Value;

const MAX_TYPE_DEPTH: usize = 16;

fn is_plain_kind(name: &str) -> bool {
    matches!(
        name,
        "flag" | "text" | "list" | "record" | "part" | "standard" | "any"
    )
}

impl<'a> Engine<'a> {
    pub(crate) fn has_when(&self, scope: &Scope<'a>) -> bool {
        self.members(scope)
            .iter()
            .any(|m| matches!(m, Member::When { .. }))
    }

    pub(crate) fn active_members(&self, id: usize, scope: &Scope<'a>) -> Found<Vec<&'a Member>> {
        let raw = self.members(scope);
        let mut out = Vec::with_capacity(raw.len());
        self.collect_active(id, scope, raw, &mut out)?;
        Ok(out)
    }

    fn collect_active(
        &self,
        id: usize,
        scope: &Scope<'a>,
        members: &'a [Member],
        out: &mut Vec<&'a Member>,
    ) -> Found<()> {
        for member in members {
            match member {
                Member::When {
                    cond,
                    members: inner,
                    span,
                } => {
                    if self.eval_when(id, scope, cond, *span)? {
                        self.collect_active(id, scope, inner, out)?;
                    }
                }
                other => out.push(other),
            }
        }
        Ok(())
    }

    pub(crate) fn eval_when(
        &self,
        id: usize,
        scope: &Scope<'a>,
        cond: &'a Expr,
        span: Span,
    ) -> Found<bool> {
        let key = span.start;
        if let Some(cached) = scope.when_cache.borrow().get(&key).copied() {
            return Ok(cached);
        }
        if !scope.when_busy.borrow_mut().insert(key) {
            return Ok(false);
        }
        let result = self.eval(id, scope.file, cond);
        scope.when_busy.borrow_mut().remove(&key);
        let val = result?;
        let Some(flag) = val.flag() else {
            return self.fail(
                scope.file,
                cond.span,
                format!("a `when` condition needs true or false, got {}", val.what()),
                "write a test such as `when has_key { ... }`",
            );
        };
        scope.when_cache.borrow_mut().insert(key, flag);
        Ok(flag)
    }

    pub(crate) fn when_member(
        &self,
        id: usize,
        scope: &Scope<'a>,
        name: &str,
    ) -> Found<Option<&'a Member>> {
        if !self.has_when(scope) {
            return Ok(None);
        }
        let active = self.active_members(id, scope)?;
        Ok(active
            .into_iter()
            .find(|m| m.name().is_some_and(|n| n.text == name)))
    }

    pub(super) fn resolve_kind_chain(
        &self,
        file: usize,
        start_name: &str,
        start_span: Span,
    ) -> Found<(String, Vec<(usize, &'a arc_syntax::Refinement)>)> {
        let mut chain = Vec::new();
        let mut cur_file = file;
        let mut cur_name = start_name.to_owned();
        let mut seen = Vec::new();
        for _ in 0..MAX_TYPE_DEPTH {
            if dims_of(&cur_name).is_some() || is_plain_kind(&cur_name) {
                return Ok((cur_name, chain));
            }
            if self.find_enum(cur_file, &cur_name).is_some() {
                return Ok(("text".to_owned(), chain));
            }
            if self.find_spec(cur_file, &cur_name).is_some() {
                return Ok(("any".to_owned(), chain));
            }
            let Some((def_file, def_idx)) = self.library.find_type(cur_file, &cur_name) else {
                return self.fail(
                    file,
                    start_span,
                    format!("there is no kind `{}`", cur_name),
                    match cur_name.as_str() {
                        "speed" => "write `velocity` for metres per second or `rate` for turns per minute",
                        _ => "use length, angle, number, text, flag, list, part, force, torque, stress, power, energy, rate, frequency, velocity, acceleration, mass, time, temperature, volume or a `type` refinement",
                    },
                );
            };
            if seen.contains(&(def_file, def_idx)) {
                return self.fail(
                    file,
                    start_span,
                    format!("type `{}` depends on itself", cur_name),
                    "base this refinement on a concrete kind such as `length`",
                );
            }
            seen.push((def_file, def_idx));
            let Some(refinement) = self.library.refinement((def_file, def_idx)) else {
                return Err(super::Halt);
            };
            chain.push((def_file, refinement));
            cur_file = def_file;
            cur_name.clone_from(&refinement.base.text);
        }
        self.fail(
            file,
            start_span,
            format!("type `{start_name}` exceeds maximum refinement depth"),
            "shorten the chain of `type` aliases",
        )
    }

    pub(super) fn check_refinements(
        &self,
        scope: &Scope<'a>,
        type_name: &str,
        chain: &[(usize, &'a arc_syntax::Refinement)],
        value: &Value,
        err_file: usize,
        field: &Field,
    ) -> Found<()> {
        let param_name = field.name.text.as_str();
        let is_standard_base = chain.last().is_some_and(|(_, r)| r.base.text == "standard");
        let subject = match (value, is_standard_base) {
            (Value::Text(raw), true) => crate::lint::standards::standard_value_or_record(raw),
            _ => value.clone(),
        };
        for &(def_file, refinement) in chain {
            let Some(pred) = &refinement.pred else {
                continue;
            };
            let lookup = |name: &str| {
                if name == "self" {
                    return Some(subject.clone());
                }
                subject.field(name.strip_prefix("self.")?).cloned()
            };
            let env = Env::default();
            let reach = Outside { names: &lookup };
            let checked = run_val(&reach, &env, pred);
            match checked {
                Ok(Value::Flag(true)) => {}
                Ok(Value::Flag(false)) => {
                    let source = self.source(def_file);
                    let pred_text = source
                        .text
                        .get(pred.span.start..pred.span.end)
                        .unwrap_or("predicate");
                    let part_name = match scope.of {
                        crate::library::Of::Part(file, part) => self
                            .library
                            .part((file, part))
                            .map_or(scope.name.as_str(), |p| p.name.text.as_str()),
                        crate::library::Of::Solid(_) => scope.name.as_str(),
                    };
                    let owner = if part_name == scope.name {
                        format!("`{part_name}`")
                    } else {
                        format!("`{part_name}` (`{}`)", scope.name)
                    };
                    return self.fail(
                        err_file,
                        field.value.span,
                        format!(
                            "{owner}.`{param_name}` (type `{type_name}`) failed `{pred_text}` for value {value}"
                        ),
                        format!("pass a value satisfying `where {pred_text}`"),
                    );
                }
                Ok(other) => {
                    return self.fail(
                        def_file,
                        pred.span,
                        format!(
                            "refinement `{}` predicate needs true or false, got {}",
                            refinement.name.text,
                            other.what()
                        ),
                        "write a comparison such as `self > 0 mm`",
                    );
                }
                Err((span, wrong)) => {
                    return self.fail(
                        def_file,
                        span,
                        format!(
                            "refinement `{}` failed for `{}`.`{param_name}`: {}",
                            refinement.name.text, scope.name, wrong.message
                        ),
                        wrong.fix,
                    );
                }
            }
        }
        Ok(())
    }
}
