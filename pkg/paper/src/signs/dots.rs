use std::collections::HashMap;

pub(crate) use crate::ink::flat::P2;

const REACH: f64 = 0.45;

#[derive(Debug, Default)]
pub(crate) struct Dots {
    pub(crate) all: Vec<P2>,
    cells: HashMap<(i64, i64), Vec<P2>>,
}

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "a place on a sheet is far inside the range"
)]
fn cell(p: P2) -> (i64, i64) {
    (p.x.floor() as i64, p.y.floor() as i64)
}

impl Dots {
    pub(crate) fn extend(&mut self, points: impl IntoIterator<Item = P2>) {
        for p in points {
            self.all.push(p);
            self.cells.entry(cell(p)).or_default().push(p);
        }
    }

    pub(crate) fn near(&self, p: P2) -> bool {
        let (low, high) = (cell(p.shift(-REACH, -REACH)), cell(p.shift(REACH, REACH)));
        (low.0..=high.0).any(|x| {
            (low.1..=high.1).any(|y| {
                let dots = self.cells.get(&(x, y));
                dots.is_some_and(|dots| dots.iter().any(|q| q.to(p) < REACH))
            })
        })
    }
}
