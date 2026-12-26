use std::cell::RefCell;

use arc_syntax::{Expr, ExprKind, Field, Member, Name, RecordItem, nearest};

use super::sugar::{Bound, Outcome, materialize_range};
use super::{Engine, FastMap, Found, Gap, Halt, Scope, State};
use crate::kind::KINDS;
use crate::library::Of;
use crate::value::Value;

impl<'a> Engine<'a> {
    pub(crate) fn thing_fields(&self, id: usize, from: usize) -> Found<Vec<(String, Value)>> {
        let scope = self.scope(id)?;
        let mut out = Vec::new();
        for member in self.members(&scope) {
            let name = match member {
                Member::In(input) => &input.name,
                Member::Set(field) | Member::Seal(field) => &field.name,
                _ => continue,
            };
            if let Ok(val) = self.peek(id, name, from) {
                out.push((name.text.clone(), val));
            }
        }
        Ok(out)
    }

    pub(crate) fn set_spread(
        &self,
        id: usize,
        scope: &Scope<'a>,
        field: &'a Field,
        of: &'a Name,
        items: &'a [RecordItem],
    ) -> Found<Value> {
        if let Some(origin) = &field.origin {
            let word = origin.basis.text();
            return self.fail(
                scope.file,
                origin.span,
                format!(
                    "`{word}` belongs to a value, and `{}` is a thing",
                    field.name.text
                ),
                format!(
                    "put it on one input: `{} {{ ... = ... {word} \"...\" }}`",
                    of.text
                ),
            );
        }
        let Some(target) = self.library.of(scope.file, &of.text) else {
            return self.missing_part_error(scope.file, of);
        };
        let mut extra = FastMap::default();
        let mut spread_fields = FastMap::default();
        for item in items {
            match item {
                RecordItem::Spread(expr) => {
                    let spread_val = self.eval(id, scope.file, expr)?;
                    match spread_val {
                        Value::Record(pairs) => {
                            for (k, v) in pairs {
                                if self.is_sealed_member(target, &k) {
                                    let tmp = Field {
                                        name: Name {
                                            text: k.clone(),
                                            span: expr.span,
                                        },
                                        value: expr.clone(),
                                        origin: None,
                                    };
                                    self.reject_sealed_override(
                                        scope.file,
                                        self.part_label(target),
                                        &tmp,
                                    )?;
                                }
                                spread_fields.remove(&k);
                                extra.insert(k, v);
                            }
                        }
                        Value::Thing { id: src_id, .. } => {
                            for (k, v) in self.thing_fields(src_id, scope.file)? {
                                spread_fields.remove(&k);
                                extra.insert(k, v);
                            }
                        }
                        other => {
                            return self.fail(
                                scope.file,
                                expr.span,
                                format!("cannot spread {} into `{}`", other.what(), of.text),
                                "spread a record or part instance with `..base`",
                            );
                        }
                    }
                }
                RecordItem::Field(f) => {
                    if self.is_sealed_member(target, &f.name.text) {
                        self.reject_sealed_override(scope.file, self.part_label(target), f)?;
                    }
                    extra.remove(&f.name.text);
                    spread_fields.insert(f.name.text.clone(), f);
                }
            }
        }
        let name = &field.name.text;
        let path = format!("{}.{name}", scope.path);
        self.fits(scope, of, target)?;
        let child = Scope {
            of: target,
            name: name.clone(),
            path: path.clone(),
            file: match target {
                Of::Part(file, _) => file,
                Of::Solid(_) => scope.file,
            },
            home: Some(id),
            given: &[],
            extra,
            spread_fields,
            span: of.span,
            gap: Gap::Told,
            state: RefCell::default(),
            when_cache: RefCell::default(),
            when_busy: RefCell::default(),
        };
        Ok(Value::Thing {
            id: self.open(child),
            path,
        })
    }

    pub(crate) fn missing_part_error<T>(&self, file: usize, of: &Name) -> Found<T> {
        if self.library.blurred(file, &of.text) {
            return Err(Halt);
        }
        let solids = KINDS.iter().map(|kind| kind.name);
        let near = nearest(&of.text, solids.chain(self.library.visible(file)));
        let files = crate::library::shelved(&of.text);
        let fix = match (near, files.as_slice()) {
            (_, [_, ..]) => format!(
                "add `use std/{}` under the first line",
                files.join("` or `use std/")
            ),
            (Some(near), _) => format!("did you mean `{near}`?"),
            _ => "run `arc search` to list the parts and solids".to_owned(),
        };
        self.fail(
            file,
            of.span,
            format!("there is no part or solid `{}`", of.text),
            fix,
        )
    }

    pub(crate) fn solve_hole(
        &self,
        id: usize,
        scope: &Scope<'a>,
        name: &Name,
        domain: &Expr,
    ) -> Found<Value> {
        let key = (id, name.text.clone());
        if !self.solving.borrow_mut().insert(key.clone()) {
            return self.fail(
                scope.file,
                domain.span,
                format!("typed hole `{}` depends on itself while solving", name.text),
                "give the candidate domain without referencing this name",
            );
        }
        let outcome = self.eval_outcome(id, scope.file, domain);
        let candidates = match outcome {
            Ok(Outcome::Val(Value::List(items))) => items,
            Ok(Outcome::Range {
                start,
                end,
                inclusive,
            }) => {
                let bound = if inclusive {
                    Bound::Inclusive
                } else {
                    Bound::Exclusive
                };
                match materialize_range(start.as_ref(), end.as_ref(), bound) {
                    Ok(items) => items,
                    Err(wrong) => {
                        self.solving.borrow_mut().remove(&key);
                        return self.fail(scope.file, domain.span, wrong.message, wrong.fix);
                    }
                }
            }
            Ok(_) => {
                self.solving.borrow_mut().remove(&key);
                return self.fail(
                    scope.file,
                    domain.span,
                    format!("typed hole `{}` domain must be a list or range", name.text),
                    "write e.g. `size = ? in [20 mm, 25 mm, 30 mm]` or `size = ? in 20..=30 mm`",
                );
            }
            Err(stop) => {
                self.solving.borrow_mut().remove(&key);
                return Err(stop);
            }
        };
        if candidates.is_empty() {
            self.solving.borrow_mut().remove(&key);
            return self.fail(
                scope.file,
                domain.span,
                format!("typed hole `{}` has no candidates", name.text),
                "provide a non-empty list or range",
            );
        }
        let checks: Vec<&Expr> = self
            .members(scope)
            .iter()
            .filter_map(|member| match member {
                Member::Check { test, .. } => Some(test),
                _ => None,
            })
            .collect();
        let sym = self.intern(&name.text);
        let saved_state = scope.state.borrow().clone();
        let saved_reports = self.reports.borrow().len();
        let prev_quiet = self.quiet_absent.replace(false);
        let mut passing: Vec<Value> = Vec::new();
        for cand in &candidates {
            {
                let mut state = scope.state.borrow_mut();
                state.clear();
                for (&k, v) in &saved_state {
                    if k != sym && !matches!(v, State::Busy) {
                        state.insert(k, v.clone());
                    }
                }
                state.insert(sym, State::Done(cand.clone()));
            }
            let report_mark = self.reports.borrow().len();
            let mut ok = true;
            for test in &checks {
                match self.eval(id, scope.file, test) {
                    Ok(Value::Flag(true)) => {}
                    _ => {
                        ok = false;
                        break;
                    }
                }
            }
            self.reports.borrow_mut().truncate(report_mark);
            if ok {
                passing.push(cand.clone());
            }
        }
        self.quiet_absent.set(prev_quiet);
        self.reports.borrow_mut().truncate(saved_reports);
        *scope.state.borrow_mut() = saved_state;
        self.solving.borrow_mut().remove(&key);
        match passing.as_slice() {
            [only] => Ok(only.clone()),
            [] => self.fail(
                scope.file,
                name.span,
                format!(
                    "no candidate satisfies checks for `{}` (tried {})",
                    name.text,
                    candidates.len()
                ),
                "widen the candidate domain or relax a check",
            ),
            many => {
                let shown: Vec<String> = many.iter().map(ToString::to_string).collect();
                self.fail(
                    scope.file,
                    name.span,
                    format!(
                        "ambiguous typed hole `{}`: {} candidates pass checks: [{}]",
                        name.text,
                        many.len(),
                        shown.join(", ")
                    ),
                    "tighten the checks or narrow the candidate domain",
                )
            }
        }
    }

    pub(super) fn set_outcome(
        &self,
        id: usize,
        scope: &Scope<'a>,
        field: &'a Field,
    ) -> Found<Outcome> {
        if let ExprKind::Spread {
            of: Some(of),
            items,
        } = &field.value.kind
        {
            return self
                .set_spread(id, scope, field, of, items)
                .map(Outcome::Val);
        }
        let has = |name: &str| self.has(scope, name);
        let Some((of, given)) = self.library.made(scope.file, field, &has) else {
            return self.eval_outcome(id, scope.file, &field.value);
        };
        if let Some(origin) = &field.origin {
            let word = origin.basis.text();
            return self.fail(
                scope.file,
                origin.span,
                format!(
                    "`{word}` belongs to a value, and `{}` is a thing",
                    field.name.text
                ),
                format!(
                    "put it on one input: `{} {{ ... = ... {word} \"...\" }}`",
                    of.text
                ),
            );
        }
        let name = &field.name.text;
        let Some(target) = self.library.of(scope.file, &of.text) else {
            return self.missing_part_error(scope.file, of);
        };
        let path = format!("{}.{name}", scope.path);
        self.fits(scope, of, target)?;
        let child = Scope {
            of: target,
            name: name.clone(),
            path: path.clone(),
            file: match target {
                Of::Part(file, _) => file,
                Of::Solid(_) => scope.file,
            },
            home: Some(id),
            given,
            extra: FastMap::default(),
            spread_fields: FastMap::default(),
            span: of.span,
            gap: Gap::Told,
            state: RefCell::default(),
            when_cache: RefCell::default(),
            when_busy: RefCell::default(),
        };
        for field in given {
            let text = field.name.text.as_str();
            if self.is_sealed_member(target, text) {
                self.reject_sealed_override(scope.file, self.part_label(target), field)?;
            }
            let open = match target {
                Of::Solid(kind) => kind.slots.iter().any(|slot| slot.name == text),
                Of::Part(..) => self
                    .members(&child)
                    .iter()
                    .any(|member| matches!(member, Member::In(input) if input.name.text == text)),
            };
            let own = |member: &Member| matches!(member, Member::Let(own) if own.name.text == text);
            let told = child.told(text).is_some() && !self.members(&child).iter().any(own);
            if open || told || self.is_hint(text) || field.value.kind == ExprKind::Hole {
                continue;
            }
            let inputs: Vec<&str> = match target {
                Of::Solid(kind) => kind.slots.iter().map(|slot| slot.name).collect(),
                Of::Part(..) => self
                    .members(&child)
                    .iter()
                    .filter_map(|member| match member {
                        Member::In(input) => Some(input.name.text.as_str()),
                        _ => None,
                    })
                    .collect(),
            };
            let list = inputs.join(", ");
            let fix = arc_syntax::nearest_within(text, inputs.iter().copied(), 2).map_or_else(
                || format!("it takes {list}"),
                |near| format!("did you mean `{near}`? it takes {list}"),
            );
            let message = format!("`{}` takes no `{text}`", of.text);
            return self.fail(scope.file, field.name.span, message, fix);
        }
        Ok(Outcome::Val(Value::Thing {
            id: self.open(child),
            path,
        }))
    }

    pub(crate) fn extra_input_fact(
        &self,
        id: usize,
        scope: &Scope<'a>,
        input: &arc_syntax::Input,
    ) -> Found<crate::model::Fact> {
        let value = self.get(id, &input.name, scope.file)?;
        if !scope.extra.contains_key(&input.name.text) {
            return Err(Halt);
        }
        let source = self.source(scope.file);
        Ok(crate::model::Fact {
            name: input.name.text.clone(),
            value,
            formula: input.name.text.clone(),
            input: true,
            hidden: false,
            file: source.name.clone(),
            line: self.source_line(scope.file, input.name.span.start),
            spot: None,
            origin: input.origin.clone(),
            rests: Vec::new(),
        })
    }
}
