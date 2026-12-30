use arc_kernel::solid::{Body, Box3};
use arc_machine::Node;

use crate::layout::table::block;
use crate::project::part::mate::{Mate, NEAR, PARALLEL, SeatKind, class};

const LARGE: f64 = 0.15;

pub(crate) struct Sort {
    kinds: Vec<usize>,
    cases: Vec<bool>,
}

impl Sort {
    pub(crate) fn new(root: &Node, bodies: &[Body]) -> Self {
        let mut kinds: Vec<usize> = (1..=bodies.len()).collect();
        for group in block::kinds(root, bodies) {
            let first = group.first().map_or(0, |own| own + 1);
            for index in group {
                if let Some(slot) = kinds.get_mut(index) {
                    *slot = first;
                }
            }
        }
        let bulk = |own: Box3| {
            let size = own.size();
            size.x * size.y * size.z
        };
        let all = bodies.iter().filter_map(Body::bounds);
        let full = all.reduce(|a, b| a.joined(&b)).map_or(0.0, bulk);
        let large = |body: &Body| body.bounds().map_or(0.0, bulk) > LARGE * full;
        Self {
            kinds,
            cases: bodies.iter().map(large).collect(),
        }
    }

    pub(crate) fn kind(&self, body: usize) -> usize {
        self.kinds.get(body).copied().unwrap_or(0)
    }

    fn case(&self, body: usize) -> bool {
        self.cases.get(body).copied().unwrap_or(false)
    }

    pub(crate) fn of(
        &self,
        body: usize,
        other: usize,
        (kind, ring): (SeatKind, bool),
    ) -> ((usize, bool), bool) {
        let own = if ring || self.case(body) {
            other
        } else if self.case(other) || kind == SeatKind::Hole {
            body
        } else {
            other
        };
        let main = kind == SeatKind::Pin || self.case(body) || self.case(other);
        ((self.kind(own), ring), main)
    }
}

pub(crate) fn aside(mates: &[Mate]) -> Vec<bool> {
    let rests = |mate: &Mate| {
        let Mate::Round {
            from,
            to,
            label,
            kind,
            main: false,
            ..
        } = mate
        else {
            return false;
        };
        mates.iter().any(|other| {
            matches!(other, Mate::Round { from: a, to: b, label: known, kind: same, main: true, .. }
                if known == label
                    && same == kind
                    && class::coaxial_within((*from, *to), (*a, *b), (PARALLEL, NEAR), f64::MAX))
        })
    };
    mates.iter().map(rests).collect()
}
