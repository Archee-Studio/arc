use super::carve::{Plan, Prism};
use super::grid::Grid;
use super::trace::{Sheet, TIE, plane};
use crate::prism::boxed;
use crate::write::number;

pub(crate) const UNSURE: &str =
    "not every other part that could fit these lines was ruled out; check it against the sheet";
pub(super) const MIRROR: &str = "its mirror image fits the same views: this is the part in first angle projection, the mirror image the one in third angle; the projection sign would decide";

pub(super) fn decides(sheet: Sheet, unseen: Option<usize>) -> &'static str {
    if sheet == Sheet::Bare {
        "hidden lines would decide, the sheet draws none"
    } else if unseen.is_some() {
        "a view from the side that is not drawn would decide"
    } else {
        "a section through it would decide"
    }
}

pub(super) fn apart(grid: &Grid, one: &[bool], two: &[bool]) -> String {
    let depth = grid.slabs(0).max(1);
    let mut low = [f64::MAX; 3];
    let mut high = [f64::MIN; 3];
    for (atom, (a, b)) in one.iter().zip(two).enumerate() {
        if a == b {
            continue;
        }
        let Some(face) = grid.faces.get(atom / depth) else {
            continue;
        };
        let slots = [atom % depth, face.cell.0, face.cell.1];
        for ((axis, slot), (low, high)) in slots
            .into_iter()
            .enumerate()
            .zip(low.iter_mut().zip(&mut high))
        {
            let start = grid.line(axis).get(slot).copied().unwrap_or(0.0);
            *low = low.min(start);
            *high = high.max(start + grid.gap(axis, slot));
        }
    }
    let ([x, y, z], [far, right, top]) = (low, high);
    format!(
        "another part fits the same lines: it differs between [{}, {}] and [{}, {}] of the {} x {} mm view, {} to {} mm deep",
        number(y),
        number(z),
        number(right),
        number(top),
        number(grid.line(1).last().copied().unwrap_or(0.0)),
        number(grid.line(2).last().copied().unwrap_or(0.0)),
        number(x),
        number(far)
    )
}

fn through(prism: &Prism, grid: &Grid) -> bool {
    prism.from == 0 && prism.to + 1 == grid.slabs(prism.axis)
}

pub(super) fn taken(unseen: Option<usize>, plan: &Plan, grid: &Grid) -> Vec<String> {
    let Some(unseen) = unseen else {
        return Vec::new();
    };
    let rest = plan.adds.iter().skip(1).chain(&plan.cuts);
    rest.filter(|prism| {
        prism.axis == unseen || boxed(&prism.ring).is_some() && !through(prism, grid)
    })
    .filter_map(|prism| {
        let own = prism.ring.extent()?;
        let levels = grid.line(prism.axis);
        let deep = levels.get(prism.to + 1)? - levels.get(prism.from)?;
        let mut sizes = [0.0; 3];
        let (p, q) = plane(prism.axis);
        for (axis, size) in [(p, own.wide()), (q, own.high()), (prism.axis, deep)] {
            if let Some(slot) = sizes.get_mut(axis) {
                *slot = size;
            }
        }
        let shown: Vec<String> = sizes
            .iter()
            .filter(|size| **size > TIE)
            .map(|size| number(*size))
            .collect();
        let word = if prism.cut { "cut" } else { "block" };
        Some(format!("the {} mm {word}", shown.join(" x ")))
    })
    .collect()
}
