use arc_kernel::solid::{Leaf, V3};

use super::ball::Bar;
use super::fill::{Fill, Short};

#[derive(Debug, Default)]
pub(super) struct Made {
    pub(super) fills: Vec<Fill>,
    pub(super) heels: Vec<Fill>,
    pub(super) bars: Vec<Bar>,
    pub(super) spots: Vec<(usize, f64)>,
    pub(super) lost: Vec<(usize, f64)>,
    pub(super) known: Vec<(V3, V3)>,
    pub(super) left: Vec<(V3, V3)>,
    pub(super) roomy: bool,
    pub(super) any: bool,
}

impl Made {
    pub(super) fn next(&self) -> Self {
        Self {
            known: self.known.clone(),
            ..Self::default()
        }
    }

    pub(super) fn lose(&mut self, open: &[usize]) {
        let each = self.spots.iter().enumerate();
        let gone = each.filter(|(at, _)| open.contains(at));
        self.lost.extend(gone.map(|(_, spot)| *spot));
    }

    pub(super) fn learn(&mut self, more: &Self) {
        self.known.clone_from(&more.known);
    }

    pub(super) fn leaves(&self) -> Vec<Leaf> {
        self.fills
            .iter()
            .chain(&self.heels)
            .map(Fill::leaf)
            .collect()
    }

    pub(super) fn join(&mut self, more: &Self) {
        self.fills.extend_from_slice(&more.fills);
        self.heels.extend_from_slice(&more.heels);
        self.known.extend_from_slice(&more.known);
        self.bars.extend_from_slice(&more.bars);
    }

    pub(super) const fn fits(&self) -> bool {
        self.roomy || !self.any
    }

    pub(super) fn whole(self) -> Result<Self, Short> {
        if self.any && !self.roomy {
            return Err(Short::Floor);
        }
        let met = |(a, b): &(V3, V3)| on(a.mix(*b, 0.5), &self.known);
        if self.left.iter().all(met) {
            Ok(self)
        } else {
            Err(Short::Wall)
        }
    }
}

pub(super) fn on(p: V3, known: &[(V3, V3)]) -> bool {
    known.iter().any(|(a, b)| {
        let (way, size) = ((*b - *a).unit(), (*b - *a).size());
        let along = (p - *a).dot(way);
        (0.0..=size).contains(&along) && (p - *a - way * along).size() < 1e-5
    })
}
