use super::{Inference, InferredFrom};
use crate::model::Node;
use crate::value::Value;

pub const MAX_HOLE_STEPS: usize = 1024;
const EPS: f64 = 1e-9;

#[derive(Clone, Debug, PartialEq)]
pub enum HoleConstraint {
    MinMm(f64),
    MaxMm(f64),
    ExactMm(f64),
    MinCount(usize),
}

impl HoleConstraint {
    #[must_use]
    pub fn allows(&self, value: &Value) -> bool {
        let Some(q) = value.number() else {
            return false;
        };
        let v = q.base;
        match *self {
            Self::MinMm(lo) => v + EPS >= lo,
            Self::MaxMm(hi) => v - EPS <= hi,
            Self::ExactMm(target) => (v - target).abs() <= EPS,
            Self::MinCount(n) => u32::try_from(n).is_ok_and(|min| v + EPS >= f64::from(min)),
        }
    }
}

pub fn narrow_hole_candidates(
    candidates: &[Value],
    constraints: &[HoleConstraint],
    check: impl Fn(&Value) -> bool,
) -> Result<Vec<Value>, String> {
    if candidates.len() > MAX_HOLE_STEPS {
        return Err(format!(
            "hole search exceeded step budget ({} > {MAX_HOLE_STEPS})",
            candidates.len()
        ));
    }
    let mut passing = Vec::new();
    for candidate in candidates {
        if constraints.iter().all(|c| c.allows(candidate)) && check(candidate) {
            passing.push(candidate.clone());
        }
    }
    if passing.is_empty() {
        return Err("no candidate satisfies join and check constraints".to_owned());
    }
    Ok(passing)
}

pub fn narrow_hole_smallest(
    path: &str,
    field: &str,
    candidates: &[Value],
    constraints: &[HoleConstraint],
    check: impl Fn(&Value) -> bool,
) -> Result<(Value, Inference), String> {
    let mut passing = narrow_hole_candidates(candidates, constraints, check)?;
    if passing.iter().all(|v| v.number().is_some()) {
        passing.sort_by(|a, b| {
            let av = a.number().map_or(f64::INFINITY, |q| q.base);
            let bv = b.number().map_or(f64::INFINITY, |q| q.base);
            av.total_cmp(&bv)
        });
        let first = passing.first().cloned().ok_or_else(|| "empty".to_owned())?;
        let first_val = first.number().map_or(0.0, |q| q.base);
        let tied = passing.iter().skip(1).any(|v| {
            v.number()
                .is_some_and(|q| (q.base - first_val).abs() <= EPS)
        });
        if tied {
            return Err(format!(
                "ambiguous hole `{path}.{field}`: multiple smallest candidates tie at {first_val}"
            ));
        }
        let inf = Inference {
            path: path.to_owned(),
            field: field.to_owned(),
            value: first.clone(),
            from: InferredFrom::HoleNarrow,
            note: format!(
                "narrowed from {} candidates to smallest passing size ({} passed)",
                candidates.len(),
                passing.len()
            ),
        };
        return Ok((first, inf));
    }
    if passing.len() == 1 {
        let only = passing
            .into_iter()
            .next()
            .ok_or_else(|| "empty".to_owned())?;
        let inf = Inference {
            path: path.to_owned(),
            field: field.to_owned(),
            value: only.clone(),
            from: InferredFrom::HoleNarrow,
            note: format!(
                "narrowed from {} candidates to unique match",
                candidates.len()
            ),
        };
        return Ok((only, inf));
    }
    Err(format!(
        "ambiguous hole `{path}.{field}`: {} candidates remain",
        passing.len()
    ))
}

pub(super) fn infer_node_holes(node: &mut Node, out: &mut Vec<Inference>) {
    let mut updates = Vec::new();
    for fact in &node.facts {
        if fact.formula.trim_start().starts_with("? in ")
            || fact.formula.trim_start().starts_with("? from ")
        {
            updates.push(Inference {
                path: node.path.clone(),
                field: fact.name.clone(),
                value: fact.value.clone(),
                from: InferredFrom::HoleNarrow,
                note: format!("solved typed hole from `{}`", fact.formula),
            });
        }
    }
    out.extend(updates);
}
