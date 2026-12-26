use std::collections::{BTreeMap, HashMap, HashSet};

use arc_syntax::store::{intern, plain};
use arc_syntax::{Basis, Expr, ExprKind, Op, Origin};
use serde::{Deserialize, Deserializer, Serialize};

use crate::ground::Users;
use crate::model::{Design, Fact};
use crate::slope::Line;
use crate::value::{Quantity, Value, combine};

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct Spot {
    pub file: usize,
    pub start: usize,
}

#[derive(Clone, Debug)]
pub struct Ask {
    pub swaps: Vec<(Spot, f64)>,
    pub study: bool,
    pub light: bool,
    pub hints: &'static [&'static str],
}

impl Default for Ask {
    fn default() -> Self {
        Self {
            swaps: Vec::new(),
            study: false,
            light: false,
            hints: &crate::eval::HINTS,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Lever {
    #[serde(default, skip_serializing_if = "plain")]
    pub spot: Spot,
    pub paths: Vec<String>,
    pub value: Value,
    #[serde(default, skip_serializing_if = "Option::is_none", flatten)]
    pub origin: Option<Origin>,
    pub file: String,
    pub line: usize,
}

impl Lever {
    #[must_use]
    pub fn free(&self) -> bool {
        let origin = self.origin.as_ref();
        origin.is_none_or(|origin| origin.basis == Basis::Assumed)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Gap {
    pub value: Value,
    pub sign: &'static str,
    pub limit: Value,
    pub gap: Value,
}

#[derive(Deserialize)]
struct Kept {
    value: Value,
    sign: String,
    limit: Value,
    gap: Value,
}

impl<'de> Deserialize<'de> for Gap {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let kept = Kept::deserialize(from)?;
        Ok(Self {
            value: kept.value,
            sign: intern(kept.sign),
            limit: kept.limit,
            gap: kept.gap,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tried {
    pub step: String,
    pub margin: Option<f64>,
    pub gap: Option<Gap>,
    pub lines: Option<Vec<Line>>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Study {
    pub levers: Vec<Lever>,
    below: HashMap<String, Vec<String>>,
    firm: HashSet<String>,
}

pub(crate) const fn literal(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Number { .. } => true,
        ExprKind::Negate(inner) => matches!(inner.kind, ExprKind::Number { .. }),
        _ => false,
    }
}

impl Study {
    pub(crate) fn new(design: &Design, users: &Users) -> Self {
        let mut found: BTreeMap<Spot, Lever> = BTreeMap::new();
        let mut firm = HashSet::new();
        for node in design.root.walk() {
            for fact in &node.facts {
                let path = format!("{}.{}", node.path, fact.name);
                let stated = |origin: &Origin| origin.basis != Basis::Assumed;
                match fact.spot {
                    Some(spot) => found
                        .entry(spot)
                        .and_modify(|lever| lever.paths.push(path.clone()))
                        .or_insert_with(|| lever(spot, path, fact)),
                    None if fact.origin.as_ref().is_some_and(stated) => {
                        firm.insert(path);
                        continue;
                    }
                    None => continue,
                };
            }
        }
        let mut below: HashMap<String, Vec<String>> = HashMap::new();
        for (name, readers) in users {
            for reader in readers {
                below.entry(reader.clone()).or_default().push(name.clone());
            }
        }
        Self {
            levers: found.into_values().collect(),
            below,
            firm,
        }
    }

    #[must_use]
    pub fn under(&self, from: &[String]) -> Vec<usize> {
        let mut known: HashSet<&str> = HashSet::new();
        let mut next: Vec<&str> = from.iter().map(String::as_str).collect();
        while let Some(path) = next.pop() {
            if known.insert(path) && !self.firm.contains(path) {
                next.extend(
                    self.below
                        .get(path)
                        .into_iter()
                        .flatten()
                        .map(String::as_str),
                );
            }
        }
        let held = |lever: &Lever| lever.paths.iter().any(|path| known.contains(path.as_str()));
        let levers = self.levers.iter().enumerate();
        levers
            .filter(|(_, lever)| held(lever))
            .map(|(index, _)| index)
            .collect()
    }

    #[must_use]
    pub fn impact(&self, seeds: &[String]) -> Vec<String> {
        let mut forward: HashMap<&str, Vec<&str>> = HashMap::new();
        for (reader, deps) in &self.below {
            for dep in deps {
                forward
                    .entry(dep.as_str())
                    .or_default()
                    .push(reader.as_str());
            }
        }
        let mut seen: std::collections::BTreeSet<&str> = std::collections::BTreeSet::new();
        let mut queue: Vec<&str> = seeds.iter().map(String::as_str).collect();
        while let Some(current) = queue.pop() {
            for &reader in forward.get(current).into_iter().flatten() {
                if seen.insert(reader) {
                    queue.push(reader);
                }
            }
        }
        seen.into_iter().map(str::to_owned).collect()
    }
}

fn lever(spot: Spot, path: String, fact: &Fact) -> Lever {
    Lever {
        spot,
        paths: vec![path],
        value: fact.value.clone(),
        origin: fact.origin.clone(),
        file: fact.file.clone(),
        line: fact.line,
    }
}

type Eval<'e> = &'e dyn Fn(&Expr) -> Option<Value>;

fn sides<'x>(expr: &'x Expr, eval: Eval<'_>) -> Option<(Op, &'x Expr, Quantity, Quantity)> {
    let ExprKind::Binary(op, a, b) = &expr.kind else {
        return None;
    };
    let (left, right) = (eval(a)?, eval(b)?);
    Some((*op, b, left.number()?.clone(), right.number()?.clone()))
}

#[must_use]
pub fn margin(expr: &Expr, eval: Eval<'_>) -> Option<f64> {
    match &expr.kind {
        ExprKind::Binary(Op::And, a, b) => Some(margin(a, eval)?.min(margin(b, eval)?)),
        ExprKind::Binary(Op::Or, a, b) => Some(margin(a, eval)?.max(margin(b, eval)?)),
        ExprKind::Not(inner) => Some(-margin(inner, eval)?),
        _ => {
            let (op, _, left, right) = sides(expr, eval)?;
            let over = left.base - right.base;
            match op {
                Op::Less | Op::AtMost => Some(-over),
                Op::More | Op::AtLeast => Some(over),
                Op::Equal => Some(-over.abs()),
                _ => None,
            }
        }
    }
}

#[must_use]
pub fn gap(expr: &Expr, eval: Eval<'_>) -> Option<Gap> {
    let holds = |expr: &Expr| eval(expr).and_then(|value| value.flag()) == Some(true);
    if let ExprKind::Binary(Op::And, a, b) = &expr.kind {
        return gap(if holds(a) { b } else { a }, eval);
    }
    let (op, second, left, right) = sides(expr, eval)?;
    let turned = match op {
        Op::Less => ">",
        Op::AtMost => ">=",
        Op::More => "<",
        Op::AtLeast => "<=",
        Op::Equal => "==",
        _ => return None,
    };
    let ExprKind::Binary(_, first, _) = &expr.kind else {
        return None;
    };
    let swap = literal(first) && !literal(second);
    let (value, sign, limit) = if swap {
        (right, turned, left)
    } else {
        (left, op.text(), right)
    };
    let off = (value.base - limit.base).abs();
    let (value, limit) = (Value::Number(value), Value::Number(limit));
    let Ok(Value::Number(gap)) = combine(Op::Sub, &value, &limit) else {
        return None;
    };
    Some(Gap {
        value,
        sign,
        limit,
        gap: Value::Number(Quantity { base: off, ..gap }),
    })
}
