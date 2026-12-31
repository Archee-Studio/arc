use crate::ink::flat::{Box2, P2};
use crate::layout::check::clash::Plate;
use crate::layout::check::clash::map::BoxGrid;
use crate::layout::table::block::mark::rank::{Ground, Seg, Wall, runs};
use crate::project::part::ring::crossed;

const TEXT_PAD: f64 = 1.2;
const TIP_PAD: f64 = 2.0;
const WALL_PAD: f64 = 3.0;

pub(super) struct RankGrid {
    texts: BoxGrid,
    dims: BoxGrid,
    outlines: BoxGrid,
    walls: BoxGrid,
}

impl RankGrid {
    pub(super) fn build(ground: &Ground<'_>) -> Self {
        let seg_box = |&(a, b): &Seg| Box2::segment(a, b);
        let wall_box = |w: &Wall| {
            let end = w.from.along(w.way, w.long);
            Box2::segment(w.from, end).padded(WALL_PAD)
        };
        Self {
            texts: BoxGrid::build(
                ground
                    .texts
                    .iter()
                    .map(|p| p.bounds().padded(TIP_PAD))
                    .collect(),
            ),
            dims: BoxGrid::build(ground.dims.iter().map(seg_box).collect()),
            outlines: BoxGrid::build(ground.outlines.iter().map(seg_box).collect()),
            walls: BoxGrid::build(ground.walls.iter().map(wall_box).collect()),
        }
    }

    pub(super) fn text_cost(
        &self,
        texts: &[Plate],
        lead: Seg,
        cover: f64,
        tip_near: f64,
    ) -> f64 {
        let mut sum = 0.0;
        let query = Box2::segment(lead.0, lead.1);
        self.texts.query(query, |idx| {
            if let Some(plate) = texts.get(idx) {
                let own = plate.bounds();
                if crate::layout::check::clash::map::seg_hits_box(
                    lead.0,
                    lead.1,
                    own.padded(TEXT_PAD),
                ) {
                    sum += cover;
                } else if own.padded(TIP_PAD).holds(lead.0) {
                    sum += tip_near;
                }
            }
            false
        });
        sum
    }

    pub(super) fn dims_crossed(&self, dims: &[Seg], lead: Seg) -> f64 {
        let mut sum = 0.0;
        self.dims.query(Box2::segment(lead.0, lead.1), |idx| {
            if dims.get(idx).is_some_and(|dim| crossed(lead, *dim)) {
                sum += 1.0;
            }
            false
        });
        sum
    }

    pub(super) fn outlines_crossed(&self, outlines: &[Seg], lead: Seg) -> f64 {
        let mut sum = 0.0;
        self.outlines.query(Box2::segment(lead.0, lead.1), |idx| {
            if outlines.get(idx).is_some_and(|own| crossed(lead, *own)) {
                sum += 1.0;
            }
            false
        });
        sum
    }

    pub(super) fn outlines_near(&self, outlines: &[Seg], tip: P2, dot: f64) -> f64 {
        let area = Box2 {
            low: tip.shift(-dot, -dot),
            high: tip.shift(dot, dot),
        };
        let mut sum = 0.0;
        self.outlines.query(area, |idx| {
            if outlines
                .get(idx)
                .is_some_and(|own| crate::layout::table::block::mark::rank::gap(*own, tip) < dot)
            {
                sum += 1.0;
            }
            false
        });
        sum
    }

    pub(super) fn walls_beside(&self, walls: &[Wall], lead: Seg) -> f64 {
        let mut count = 0_u32;
        self.walls.query(Box2::segment(lead.0, lead.1), |idx| {
            if walls.get(idx).is_some_and(|w| runs(lead, w)) {
                count += 1;
            }
            count >= 2
        });
        f64::from(count)
    }
}
