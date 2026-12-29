use std::collections::BTreeMap;

use arc_syntax::{Expr, ExprKind, Field, Member, Op, Path};
use serde::{Deserialize, Serialize};

use crate::eval::Engine;
use crate::lever::{Spot, literal};
use crate::library::Of;
use crate::value::Value;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Line {
    pub base: f64,
    pub slopes: BTreeMap<Spot, f64>,
}

impl Line {
    const fn flat(base: f64) -> Self {
        Self {
            base,
            slopes: BTreeMap::new(),
        }
    }

    fn by(mut self, size: f64) -> Self {
        self.base *= size;
        self.slopes.values_mut().for_each(|slope| *slope *= size);
        self
    }

    fn plus(mut self, other: &Self) -> Self {
        self.base += other.base;
        for (spot, slope) in &other.slopes {
            *self.slopes.entry(*spot).or_default() += slope;
        }
        self
    }
}

impl<'a> Engine<'a> {
    pub(crate) fn lines(&self, id: usize, file: usize, test: &'a Expr) -> Option<Vec<Line>> {
        let ExprKind::Binary(op, a, b) = &test.kind else {
            return None;
        };
        if *op == Op::And {
            let mut all = self.lines(id, file, a)?;
            all.extend(self.lines(id, file, b)?);
            return Some(all);
        }
        let over = |a, b| {
            Some(
                self.term(id, file, a)?
                    .plus(&self.term(id, file, b)?.by(-1.0)),
            )
        };
        Some(match op {
            Op::Less | Op::AtMost => vec![over(b, a)?],
            Op::More | Op::AtLeast => vec![over(a, b)?],
            Op::Equal => vec![over(a, b)?, over(b, a)?],
            _ => return None,
        })
    }

    fn line(&self, id: usize, file: usize, expr: &'a Expr) -> Option<Line> {
        if literal(expr) {
            let value = self.eval(id, file, expr).ok()?;
            let base = value.number()?.base;
            if self.library(file) {
                return Some(Line::flat(base));
            }
            let spot = Spot {
                file,
                start: expr.span.start,
            };
            return Some(Line {
                base: 0.0,
                slopes: BTreeMap::from([(spot, 1.0)]),
            });
        }
        match &expr.kind {
            ExprKind::Negate(inner) => Some(self.line(id, file, inner)?.by(-1.0)),
            ExprKind::Path(path) => self.named(id, path),
            ExprKind::Binary(op, a, b) => {
                let (a, b) = (self.term(id, file, a)?, self.term(id, file, b)?);
                match op {
                    Op::Add => Some(a.plus(&b)),
                    Op::Sub => Some(a.plus(&b.by(-1.0))),
                    Op::Mul if b.slopes.is_empty() => Some(a.by(b.base)),
                    Op::Mul if a.slopes.is_empty() => Some(b.by(a.base)),
                    Op::Div if b.slopes.is_empty() => Some(a.by(1.0 / b.base)),
                    Op::Power if a.slopes.is_empty() && b.slopes.is_empty() => {
                        Some(Line::flat(a.base.powf(b.base)))
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }

    fn term(&self, id: usize, file: usize, expr: &'a Expr) -> Option<Line> {
        if literal(expr) {
            let value = self.eval(id, file, expr).ok()?;
            return Some(Line::flat(value.number()?.base));
        }
        self.line(id, file, expr)
    }

    fn named(&self, id: usize, path: &Path) -> Option<Line> {
        let scope = self.scope(id).ok()?;
        let (last, steps) = path.names.split_last()?;
        let first = path.names.first()?;
        if !self.has(&scope, &first.text) {
            return (first.text == "pi" && steps.is_empty())
                .then(|| Line::flat(std::f64::consts::PI));
        }
        let mut id = id;
        for name in steps {
            let file = self.scope(id).ok()?.file;
            let Ok(Value::Thing { id: next, .. }) = self.get(id, name, file) else {
                return None;
            };
            id = next;
        }
        self.behind(id, &last.text)
    }

    fn behind(&self, id: usize, name: &str) -> Option<Line> {
        let scope = self.scope(id).ok()?;
        if self.is_hint(name) {
            return None;
        }
        let key = (id, name.to_owned());
        if let Some(known) = self.slopes.borrow().get(&key) {
            return known.clone();
        }
        let given = |field: &'a Field| {
            let home = scope.home?;
            self.line(home, self.scope(home).ok()?.file, &field.value)
        };
        let found = match (scope.of, self.member(&scope, name)) {
            (Of::Part(..), Some(Member::In(input))) => match scope.given(name) {
                Some(field) => given(field),
                None => self.line(id, scope.file, input.value.as_ref()?),
            },
            (Of::Part(..), Some(Member::Let(field) | Member::Seal(field) | Member::Set(field))) => {
                self.line(id, scope.file, &field.value)
            }
            (Of::Solid(_), _) => scope.given(name).and_then(given),
            _ => None,
        };
        self.slopes.borrow_mut().insert(key, found.clone());
        found
    }
}
