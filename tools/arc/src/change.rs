mod act;
mod doc;
mod facts;
mod find;
mod give;
mod layout;
mod line;
mod ops;
mod patterns;
mod pick;
mod rename;
mod sizes;
mod text;
mod want;
mod whole;

use std::cell::Cell;
use std::collections::BTreeMap;

use arc_design::{Value, evaluate, explain};
use arc_syntax::{Act, Change, Deed, Expr, Lines as _, Report, Source, Touch, nearest, parse};
use layout::{place, twin};
use line::{corner, edge, stretch};
use sizes::radii;
use text::{balloon, tell};

use crate::folder::find as files;
use doc::sheet::Sheet;
use find::{FACTS, Found, KINDS, MORE, Target};
use give::Given;
use line::path::Path as Shape;

const SHOWN: usize = 12;

pub(crate) fn short(value: f64) -> String {
    let text = format!("{value:.4}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0" } else { text }.to_owned()
}

type Failed = Vec<Report>;

struct Run<'s> {
    source: &'s Source,
    sheet: &'s mut Sheet,
    said: String,
    tally: BTreeMap<(&'static str, &'static str), usize>,
}

impl Run<'_> {
    fn look(&self, expr: &Expr, bind: &str, one: &Found) -> Result<Option<Value>, Failed> {
        let absent = Cell::new(false);
        let names = |text: &str| {
            if text == bind {
                return one.fact("handle").or_else(|| one.fact("name")).cloned();
            }
            let name = text.strip_prefix(bind)?.strip_prefix('.')?;
            if name == "kind" {
                return Some(Value::Text(one.kind.to_owned()));
            }
            let held = one.fact(name).cloned();
            absent.set(absent.get() || (held.is_none() && FACTS.contains(&name)));
            held
        };
        match evaluate(expr, self.source, &names) {
            Ok(value) => Ok(Some(value)),
            Err(_) if absent.get() => Ok(None),
            Err(mut report) => {
                if report.message.starts_with("there is no") {
                    let held = one.facts.iter().map(|(name, _)| *name);
                    let all: Vec<&str> = held.collect();
                    report.fix = format!("a {} has {}", one.kind, all.join(", "));
                }
                Err(vec![report])
            }
        }
    }

    fn chosen(&self, change: &Change) -> Result<Vec<Found>, Failed> {
        let Some((bind, kind)) = &change.bind else {
            return Ok(Vec::new());
        };
        let known = KINDS.into_iter().chain(MORE);
        if !known.clone().any(|own| own == kind.text) {
            let near = nearest(&kind.text, known.clone());
            let fix = near.map_or_else(
                || format!("a drawing has {}", known.collect::<Vec<_>>().join(", ")),
                |near| format!("did you mean `{near}`?"),
            );
            let message = format!("nothing in a drawing is called `{}`", kind.text);
            return Err(vec![Report::new(self.source, kind.span, message, fix)]);
        }
        let all = find::all(&kind.text, &self.sheet.doc);
        let total = all.len();
        let mut out = Vec::new();
        for one in all {
            let mut keep = true;
            for test in &change.filters {
                let Some(value) = self.look(test, &bind.text, &one)? else {
                    keep = false;
                    break;
                };
                let Some(flag) = value.flag() else {
                    let message = format!("`where` needs true or false, got {}", value.what());
                    let fix = "write a test such as c.d > 5 mm";
                    return Err(vec![Report::new(self.source, test.span, message, fix)]);
                };
                if !flag {
                    keep = false;
                    break;
                }
            }
            if keep {
                out.push(one);
            }
        }
        for (touch, expr) in &change.picks {
            let path = self.area(*touch, expr)?;
            out = pick::picked(
                &self.sheet.doc,
                pick::open(&self.sheet.doc, out),
                *touch,
                &path,
            );
        }
        if out.is_empty() {
            let message = format!("change `{}` finds nothing", change.name.text);
            let shut = (kind.text == balloon::KIND)
                .then(|| balloon::closed(&arc_drawing::labels(&self.sheet.doc)))
                .flatten();
            let fix = if let Some(shut) = shut {
                shut
            } else if total == 0 {
                format!("the drawing has no {}", kind.text)
            } else {
                format!(
                    "the drawing has {}; leave out a `where`, or the acts, to list them",
                    tell::many(total, &kind.text)
                )
            };
            return Err(vec![Report::new(
                self.source,
                change.name.span,
                message,
                fix,
            )]);
        }
        self.counted(change, &out)?;
        Ok(out)
    }

    fn settled(&self, expr: &Expr, value: Value) -> Result<Value, Failed> {
        place::settled(&self.sheet.doc, value).map_err(|message| {
            let fix = "a handle comes from a listing: `for e in entity` with nothing else";
            vec![Report::new(self.source, expr.span, message, fix)]
        })
    }

    fn area(&self, touch: Touch, expr: &Expr) -> Result<Shape, Failed> {
        let value = evaluate(expr, self.source, &|_| None).map_err(|one| vec![one])?;
        let value = self.settled(expr, value)?;
        let path =
            want::points(touch.text(), &value).and_then(|spots| pick::outline(touch, &spots));
        path.map_err(|message| {
            let fix = format!("write {} [[0 mm, 0 mm], [50 mm, 20 mm]]", touch.text());
            vec![Report::new(self.source, expr.span, message, fix)]
        })
    }

    fn counted(&self, change: &Change, found: &[Found]) -> Result<(), Failed> {
        let names = |text: &str| (text == "count").then(|| tell::times(found.len()));
        for test in &change.checks {
            let value = evaluate(test, self.source, &names).map_err(|mut report| {
                if report.message.starts_with("there is no") {
                    "in a change `check` knows only `count`, how many were found"
                        .clone_into(&mut report.fix);
                }
                vec![report]
            })?;
            if value.flag() == Some(true) {
                continue;
            }
            let told = explain(self.source, test, &|expr| {
                evaluate(expr, self.source, &names).ok()
            });
            let some: Vec<String> = found.iter().take(6).map(Found::label).collect();
            let fix = format!("it finds {}; say more in `where`", some.join(", "));
            let message = format!("change `{}`: {told} does not hold", change.name.text);
            return Err(vec![Report::new(self.source, test.span, message, fix)]);
        }
        Ok(())
    }

    fn given(&self, act: &Act, bind: &str, one: Option<&Found>) -> Result<Given, Failed> {
        let mut out = Vec::new();
        for field in &act.fields {
            let value = match one {
                Some(one) => self.look(&field.value, bind, one)?.ok_or_else(|| {
                    let text = self
                        .source
                        .text
                        .get(field.value.span.start..field.value.span.end);
                    let message = format!(
                        "{} does not have everything in `{}`",
                        one.label(),
                        text.unwrap_or("")
                    );
                    let fix = "choose only entities that do, with `for` or `where`";
                    vec![Report::new(self.source, field.value.span, message, fix)]
                })?,
                None => evaluate(&field.value, self.source, &|_| None).map_err(|one| vec![one])?,
            };
            let value = self.settled(&field.value, value)?;
            out.push((field.name.text.clone(), value));
        }
        Ok(out)
    }

    fn deed(
        &mut self,
        act: &Act,
        (bind, area): (&str, Option<&Shape>),
        one: Option<&Found>,
    ) -> Result<(), Failed> {
        let given = self.given(act, bind, one)?;
        let doc = &mut self.sheet.doc;
        let partners = match act.deed {
            Deed::Corner => corner::partners(doc, &given),
            _ => Vec::new(),
        };
        let partners = partners.into_iter().map(Target::Drawn);
        let partners: Vec<Found> = partners.filter_map(|own| find::tell(&own, doc)).collect();
        let target = one.map(|one| &one.target);
        let mut fresh = Vec::new();
        let done = match (act.deed, target) {
            (Deed::Add, beside) => act::add(doc, &act.on.text, &given, beside).map(|own| {
                fresh.push(own);
            }),
            (Deed::Set, Some(target)) => give::set(doc, target, &given),
            (Deed::Move, Some(Target::Balloon(key))) => balloon::shove(doc, *key, &given),
            (Deed::Delete, Some(Target::Balloon(key))) => balloon::gone(doc, *key),
            (Deed::Move, Some(target)) => act::shove(doc, target, &given),
            (Deed::Delete, Some(target)) => act::delete(doc, target),
            (Deed::Cut, Some(target)) => edge::cut(doc, target, &given).map(|own| {
                fresh.extend(own);
            }),
            (Deed::Extend, Some(target)) => edge::extend(doc, target, &given),
            (Deed::Corner, Some(target)) => corner::corner(doc, target, &given).map(|own| {
                fresh.extend(own);
            }),
            (Deed::Stretch, Some(target)) => stretch::stretch(doc, target, &given, area),
            (Deed::Copy, Some(target)) => act::copy(doc, target, &given).map(|own| {
                fresh.extend(own);
            }),
            (Deed::Align | Deed::Renumber, _) => Ok(()),
            (_, None) => Err(format!("`{}` needs a `for`", act.deed.text())),
        };
        let place = one.map_or_else(String::new, |one| format!("{}: ", one.label()));
        done.map_err(|message| {
            let fix = "nothing was written; change this line or what `where` finds";
            vec![Report::new(
                self.source,
                act.span,
                format!("{place}{message}"),
                fix,
            )]
        })?;
        for was in partners {
            let now = find::tell(&was.target, &self.sheet.doc);
            let moved = now.map(|now| tell::differ(&was, &now)).unwrap_or_default();
            if !moved.is_empty() {
                *self.tally.entry(("changed", was.kind)).or_default() += 1;
                self.said
                    .line(format_args!("  ~ {}: {}", was.label(), moved.join("; ")));
            }
        }
        for handle in fresh {
            if let Some(own) = find::tell(&Target::Drawn(handle), &self.sheet.doc) {
                *self.tally.entry(("added", own.kind)).or_default() += 1;
                if act.deed != Deed::Copy {
                    self.said.line(format_args!("  + {}", tell::told(&own)));
                }
            }
        }
        Ok(())
    }

    fn whole(&mut self, act: &Act, found: &[Found]) -> Result<(), Failed> {
        let given = self.given(act, "", None)?;
        let said = whole::deed(self.sheet, act.deed, found, &given).map_err(|message| {
            let fix = "nothing was written; change this line or what `where` finds";
            vec![Report::new(self.source, act.span, message, fix)]
        })?;
        for line in said {
            self.said.line(format_args!("  {line}"));
        }
        Ok(())
    }

    fn drawn(&self, one: &Found) -> Option<acadrust::EntityType> {
        match one.target {
            Target::Drawn(handle) => self.sheet.doc.get_entity(handle).cloned(),
            _ => None,
        }
    }

    fn change(&mut self, change: &Change) -> Result<(), Failed> {
        let found = self.chosen(change)?;
        let bind = change.bind.as_ref().map_or("", |(name, _)| &name.text);
        let name = &change.name.text;
        if let Some((_, kind)) = &change.bind {
            let count = tell::many(found.len(), &kind.text);
            self.said.line(format_args!("{name}: {count}"));
        } else {
            self.said.line(format_args!("{name}:"));
        }
        for act in &change.acts {
            let known = act.on.text == bind || act.deed == Deed::Add;
            if !known {
                let message = format!("`{}` is not what this change found", act.on.text);
                let fix = format!("write `{} {bind}`", act.deed.text());
                return Err(vec![Report::new(self.source, act.on.span, message, fix)]);
            }
        }
        if change.bind.is_none() {
            for act in &change.acts {
                self.deed(act, ("", None), None)?;
            }
            return Ok(());
        }
        let touching = change.picks.iter().find(|(own, _)| *own == Touch::Touching);
        let area = touching
            .map(|(own, expr)| self.area(*own, expr))
            .transpose()?;
        for act in change.acts.iter().filter(|act| whole::whole(act)) {
            self.whole(act, &found)?;
        }
        let mut at = 0;
        for one in &found {
            let was = self.drawn(one);
            for act in change.acts.iter().filter(|act| !whole::whole(act)) {
                self.deed(act, (bind, area.as_ref()), Some(one))?;
            }
            let same = was == self.drawn(one);
            let still = !change.acts.is_empty() && was.is_some() && same;
            if still && change.acts.iter().all(|act| act.deed == Deed::Stretch) {
                continue;
            }
            let now = find::tell(&one.target, &self.sheet.doc);
            let line = match &now {
                _ if change.acts.is_empty() => format!("    {}", tell::told(one)),
                None => {
                    *self.tally.entry(("deleted", one.kind)).or_default() += 1;
                    format!("  - {}", tell::told(one))
                }
                Some(now) => {
                    let mut moved = tell::differ(one, now);
                    if moved.is_empty() && !same {
                        moved.push("moved or reshaped".to_owned());
                    }
                    if moved.is_empty()
                        && change.acts.iter().all(whole::whole)
                        && !change.acts.is_empty()
                    {
                        continue;
                    }
                    if !moved.is_empty() {
                        *self.tally.entry(("changed", one.kind)).or_default() += 1;
                    }
                    format!("  ~ {}: {}", one.label(), moved.join("; "))
                }
            };
            if at < SHOWN {
                self.said
                    .line(format_args!("{}", line.trim_end_matches(": ")));
            } else if at == SHOWN {
                let more = found.len() - SHOWN;
                self.said.line(format_args!("    and {more} more"));
            }
            at += 1;
        }
        Ok(())
    }
}

fn apply(file: &str, sheet: &mut Sheet, edits: &[String]) -> Result<String, String> {
    let mut said = String::new();
    let mut tally = BTreeMap::new();
    for path in edits {
        let text = files::file(path).ok_or_else(|| format!("{path} cannot be read\n"))?;
        let source = Source::new(path.as_str(), text);
        let (read, reports) = parse(&source);
        if !reports.is_empty() {
            return Err(files::shown(&reports));
        }
        if read.changes.is_empty() {
            return Err(format!(
                "{path} holds no `change`\n    fix: write change bore {{ for c in circle, then `set c {{ d = 55 mm }}` }}\n"
            ));
        }
        let mut run = Run {
            source: &source,
            sheet: &mut *sheet,
            said: std::mem::take(&mut said),
            tally: std::mem::take(&mut tally),
        };
        for change in &read.changes {
            run.change(change)
                .map_err(|reports| files::shown(&reports))?;
        }
        (said, tally) = (run.said, run.tally);
    }
    let notes = tell::notes(sheet.before(), &sheet.doc).into_iter();
    for note in notes.chain(radii::notes(sheet.before(), &sheet.doc)) {
        said.line(format_args!("note: {}", note.text));
    }
    for line in twin::left(file, sheet.before(), &sheet.doc) {
        said.line(format_args!("{line}"));
    }
    let mut parts = Vec::new();
    for word in ["changed", "added", "deleted"] {
        let own = tally.iter().filter(|((own, _), _)| *own == word);
        let own: Vec<String> = own
            .map(|((_, kind), count)| tell::many(*count, kind))
            .collect();
        if !own.is_empty() {
            parts.push(format!("{word} {}", own.join(", ")));
        }
    }
    if parts.is_empty() {
        parts.push("nothing changed".to_owned());
    }
    said.add(format_args!("{}", parts.join("; ")));
    Ok(said)
}

pub use doc::agent::{Area, Changed, Limits, Look, sheet_change, sheet_edit, sheet_read};
pub(crate) use doc::agent::{Drawing, listed};
pub(crate) use doc::file::{check, write};
#[cfg(feature = "coordinator")]
pub use doc::live::{LiveSheet, State as SheetState};
pub use doc::verdict::{Doubt, SheetCheck, Verdict};
pub use ops::Edited;
