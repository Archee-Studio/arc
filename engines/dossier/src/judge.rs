use arc_design::{Check, Design, Node, Quantity, Value};
use arc_syntax::{Expr, ExprKind, Op, Path, Source, expression, unit};

use super::graph::{Graph, forceful, inside, shapeless};
use super::rule::{Verdict, Way};
use super::speech::{Speech, clause, plain};
use super::sum::sum;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Weight {
    Small,
    Fit,
    Main,
}

#[derive(Clone)]
pub(super) struct Sides<'d> {
    pub(super) node: &'d Node,
    pub(super) value: String,
    pub(super) limit: String,
    pub(super) way: Way,
    pub(super) margin: f64,
    pub(super) sizes: bool,
    counts: bool,
    pub(super) left: String,
    pub(super) right: String,
}

pub(super) struct Row<'d> {
    pub(super) node: &'d Node,
    pub(super) check: &'d Check,
    pub(super) sides: Option<Sides<'d>>,
    pub(super) weight: Weight,
}

impl Sides<'_> {
    pub(super) fn text(&self) -> String {
        format!("{} {} {}", self.value, self.way.mark(), self.limit)
    }
}

const fn way(op: Op) -> Option<Way> {
    match op {
        Op::Less => Some(Way::Below),
        Op::AtMost => Some(Way::AtMost),
        Op::More => Some(Way::Above),
        Op::AtLeast => Some(Way::AtLeast),
        _ => None,
    }
}

fn parsed(text: &str) -> Option<Value> {
    let text = text.trim();
    let text = text
        .strip_suffix(')')
        .and_then(|text| text.rsplit_once('('))
        .map_or(text, |(_, value)| value);
    let mut words = text.split_whitespace();
    let number: f64 = words.next()?.parse().ok()?;
    let Some(name) = words.next() else {
        return Some(Value::Number(Quantity::plain(number)));
    };
    let unit = unit(name)?;
    Some(Value::Number(Quantity {
        dims: unit.dims,
        unit: Some(unit.name),
        ..Quantity::plain(number * unit.factor)
    }))
}

fn told(check: &Check, op: Op) -> Option<(Value, Value)> {
    let (a, b) = check.detail.rsplit_once(&format!(" {} ", op.text()))?;
    Some((parsed(a)?, parsed(b)?))
}

struct Judge<'g, 'd> {
    graph: &'g Graph<'d>,
    speech: Speech,
    check: &'d Check,
    node: &'d Node,
    hops: usize,
}

const HOPS: usize = 8;

impl<'d> Judge<'_, 'd> {
    fn behind(&self, path: &Path) -> Option<Sides<'d>> {
        let (place, used) = self.graph.find(self.node, path)?;
        let at = self.graph.origin(place);
        let flag = at.fact.value.flag() == Some(true);
        if used != path.names.len() || !flag || self.hops > HOPS {
            return None;
        }
        let judge = Self {
            node: self.graph.scope(at),
            hops: self.hops + 1,
            ..*self
        };
        let source = Source::new("", at.fact.formula.as_str());
        judge.sides(&source, expression(&source).0.as_ref()?)
    }

    fn sides(&self, source: &Source, expr: &Expr) -> Option<Sides<'d>> {
        match &expr.kind {
            ExprKind::Path(path) => self.behind(path),
            ExprKind::Binary(Op::And, a, b) => {
                let all = [a, b].into_iter().filter_map(|one| self.sides(source, one));
                all.min_by(|a, b| a.margin.total_cmp(&b.margin))
            }
            ExprKind::Binary(Op::Or, a, b) => {
                let true_one = |one: &&Expr| {
                    let value = sum(self.graph, self.node, one);
                    value.and_then(|value| value.flag()) == Some(true)
                };
                let held = [&**a, &**b].into_iter().filter(true_one);
                let all = held.filter_map(|one| self.sides(source, one));
                all.max_by(|a, b| a.margin.total_cmp(&b.margin))
            }
            ExprKind::Binary(op, a, b) => {
                let way = way(*op)?;
                let pair = || {
                    let next = |expr| sum(self.graph, self.node, expr);
                    Some((next(a)?, next(b)?))
                };
                let told = || told(self.check, *op).filter(|_| self.hops == 0);
                let (value, limit) = told().or_else(pair)?;
                let (x, y) = (value.number()?, limit.number()?);
                let hidden = self.hops > 0 && !forceful(x.dims);
                if y.base == 0.0 || hidden {
                    return None;
                }
                let long = |one: &Quantity| {
                    let [length, mass, time, heat, _] = one.dims;
                    length != 0 && [mass, time, heat] == [0; 3]
                };
                let text = |expr: &Expr| {
                    let text = source.text.get(expr.span.start..expr.span.end);
                    text.unwrap_or_default().to_owned()
                };
                let (value, limit) = self.speech.pair((x, y), way);
                let whole = |one: &Quantity| one.dims == [0; 5] && one.base.fract() == 0.0;
                Some(Sides {
                    node: self.node,
                    value,
                    limit,
                    way,
                    margin: way.room(x.base, y.base),
                    sizes: long(x) || long(y),
                    counts: x.base == 0.0 || (whole(x) && whole(y)),
                    left: text(a),
                    right: text(b),
                })
            }
            _ => None,
        }
    }
}

const fn bare(expr: &Expr) -> bool {
    matches!(expr.kind, ExprKind::Path(_))
}

pub(super) fn rows<'d>(design: &'d Design, graph: &Graph<'d>, speech: Speech) -> Vec<Row<'d>> {
    let rows = design.checks.iter().filter_map(|check| {
        let node = graph.node(&check.path)?;
        let source = Source::new("", check.test.as_str());
        let (expr, _) = expression(&source);
        let judge = Judge {
            graph,
            speech,
            check,
            node,
            hops: 0,
        };
        let sides = expr.as_ref().and_then(|expr| judge.sides(&source, expr));
        let method = graph.method(node);
        let loaded = graph.loaded(&check.test, node, &method.path);
        let own = !check.file.starts_with("std/");
        let told = sides.is_some() || expr.as_ref().is_some_and(bare);
        let sizes = sides.as_ref().is_some_and(|sides| sides.sizes);
        let weight = match (&sides, own) {
            (Some(_), true) if loaded || !sizes => Weight::Main,
            (_, true) => Weight::Fit,
            (Some(sides), _) if sides.counts => Weight::Small,
            (Some(_), _) if loaded && !sizes => Weight::Main,
            _ if loaded && told && shapeless(method) => Weight::Main,
            _ => Weight::Small,
        };
        Some(Row {
            node,
            check,
            sides,
            weight,
        })
    });
    rows.collect()
}

pub(super) fn self_identity(
    left: &str,
    right: &str,
    value: &str,
    limit: &str,
    way: Way,
    verdict: Verdict,
) -> bool {
    if verdict != Verdict::Holds || !matches!(way, Way::AtLeast | Way::AtMost) || value != limit {
        return false;
    }
    let literal = |text: &str| {
        matches!(
            super::trim::parsed(text).map(|expr| expr.kind),
            Some(ExprKind::Number { .. })
        )
    };
    left.trim() == right.trim() || (literal(left) && literal(right))
}

impl Row<'_> {
    pub(super) fn identity(&self) -> bool {
        self.sides.as_ref().is_some_and(|sides| {
            self_identity(
                &sides.left,
                &sides.right,
                &sides.value,
                &sides.limit,
                sides.way,
                self.check.pass.into(),
            )
        })
    }

    pub(super) fn say(&self, speech: Speech) -> String {
        let say = self.check.say.as_deref().unwrap_or(&self.check.test);
        if !self.check.pass && !speech.foreign {
            return plain_words(say);
        }
        let say = say.split(';').next().unwrap_or(clause(say));
        speech.warned(self.node, &plain_words(say))
    }

    pub(super) fn under(&self, head: &str) -> bool {
        inside(&self.node.path, head)
    }

    pub(super) fn main(&self) -> bool {
        self.weight == Weight::Main || !self.check.pass
    }

    pub(super) fn headline(&self) -> bool {
        let sides = self.sides.as_ref();
        self.weight == Weight::Main && sides.is_some_and(|sides| !sides.sizes)
    }
}

fn plain_words(text: &str) -> String {
    if text.contains(' ') {
        text.to_owned()
    } else {
        plain(text)
    }
}

pub(super) fn force(value: &Value) -> bool {
    value.number().is_some_and(|number| forceful(number.dims))
}
