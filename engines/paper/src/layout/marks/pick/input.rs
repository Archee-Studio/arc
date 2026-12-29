use crate::layout::marks::form::Form;
use crate::layout::marks::pick::{Pick, Shape};

const FAR: f64 = 6.0;
const NEAR: f64 = 0.06;
const STILL: f64 = 0.03;

#[derive(Debug)]
pub(crate) struct Input {
    pub(crate) name: String,
    pub(crate) by: f64,
    pub(crate) form: Form,
}

fn spot(pick: &Pick) -> (usize, [f64; 6]) {
    match &pick.shape {
        Shape::Along {
            a,
            b,
            upright: true,
            ..
        } => (0, [a.y, b.y, 0.0, 0.0, 0.0, 0.0]),
        Shape::Along { a, b, .. } => (1, [a.x, b.x, 0.0, 0.0, 0.0, 0.0]),
        Shape::Ring {
            at, r, whole: true, ..
        } => (2, [at.x, at.y, *r, 0.0, 0.0, 0.0]),
        Shape::Ring { at, r, .. } => (3, [at.x, at.y, *r, 0.0, 0.0, 0.0]),
        Shape::Slant { a, b, way } => (4, [a.x, a.y, b.x, b.y, way.x, way.y]),
        Shape::Angle { at, .. } => (5, [at.x, at.y, pick.value, 0.0, 0.0, 0.0]),
        Shape::Lead { at, r, .. } => (6, [at.x, at.y, *r, 0.0, 0.0, 0.0]),
    }
}

fn gain(pick: &Pick, moved: &[Pick], by: f64) -> Option<f64> {
    let (kind, own) = spot(pick);
    let near = moved.iter().filter_map(|next| {
        let (other, spot) = spot(next);
        let gaps = own.iter().zip(&spot).map(|(a, b)| (a - b).abs());
        let gap = gaps.fold(0.0, f64::max);
        (kind == other && gap < FAR * by).then_some((gap, next.value))
    });
    let (_, value) = near.reduce(|a, b| if b.0 < a.0 { b } else { a })?;
    Some((value - pick.value).abs() / by)
}

pub(crate) struct Owned {
    pub(crate) picks: Vec<Option<usize>>,
    pub(crate) shown: Vec<bool>,
}

fn says(pick: &Pick, gains: &[Vec<Option<f64>>], row: usize) -> Option<usize> {
    let mut found = None;
    for (index, gains) in gains.iter().enumerate() {
        let gain = gains.get(row).copied().flatten()?;
        if gain < STILL {
            continue;
        }
        let ring = matches!(pick.shape, Shape::Ring { .. });
        let same = |wanted: f64| (gain - wanted).abs() < NEAR;
        let one = same(1.0) || (ring && (same(2.0) || same(0.5)));
        if found.is_some() || !one {
            return None;
        }
        found = Some(index);
    }
    found
}

pub(crate) fn owned(picks: &[Pick], moved: &[(f64, Vec<Pick>)]) -> Owned {
    let gains = moved.iter().map(|(by, moved)| {
        let gains = picks.iter().map(|pick| gain(pick, moved, *by));
        gains.collect()
    });
    let gains: Vec<Vec<Option<f64>>> = gains.collect();
    let says = |(row, pick)| says(pick, &gains, row);
    let turns = |gain: &Option<f64>| gain.is_none_or(|gain| gain >= STILL);
    Owned {
        picks: picks.iter().enumerate().map(says).collect(),
        shown: gains.iter().map(|gains| gains.iter().any(turns)).collect(),
    }
}
