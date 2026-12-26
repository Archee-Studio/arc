use arc_cad::P2;

use crate::ring::Area;

const GAP: f64 = 15.0;
const CLEAR: f64 = 4.0;
const STEP: f64 = 2.0;
const FAR: usize = 1500;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Bound {
    Sheet,
    None,
}

pub(super) struct Field {
    pub(super) blocks: Vec<Area>,
    pub(super) limit: Option<Area>,
    pub(super) unit: f64,
}

pub(super) struct Want {
    pub(super) turn: usize,
    pub(super) way: P2,
    pub(super) word: String,
    pub(super) shift: P2,
    pub(super) from: Area,
}

#[derive(Default)]
pub(super) struct Spot {
    pub(super) turn: usize,
    pub(super) shift: P2,
    pub(super) word: String,
}

fn by(area: Area, shift: P2) -> Area {
    Area {
        low: area.low.shift(shift.x, shift.y),
        high: area.high.shift(shift.x, shift.y),
    }
}

impl Field {
    fn inside(&self, own: Area) -> bool {
        let edge = CLEAR * self.unit;
        self.limit.is_none_or(|limit| {
            own.low.x > limit.low.x + edge
                && own.low.y > limit.low.y + edge
                && own.high.x < limit.high.x - edge
                && own.high.y < limit.high.y - edge
        })
    }

    fn clear(&self, own: Area) -> bool {
        let gap = CLEAR * self.unit;
        !self.blocks.iter().any(|block| own.meets(*block, gap))
    }

    fn whole(&self) -> Option<Area> {
        self.blocks.iter().copied().reduce(Area::joined)
    }

    fn slide(&self, own: Area, want: &Want, bound: Bound) -> Option<(f64, P2)> {
        let start = if want.way.x > 0.0 {
            want.from.high.x - own.low.x
        } else if want.way.x < 0.0 {
            own.high.x - want.from.low.x
        } else if want.way.y > 0.0 {
            want.from.high.y - own.low.y
        } else {
            own.high.y - want.from.low.y
        };
        let mut far = GAP.mul_add(self.unit, start);
        for _ in 0..FAR {
            let slid = P2::new(
                if want.way.x == 0.0 {
                    want.shift.x
                } else {
                    far * want.way.x
                },
                if want.way.y == 0.0 {
                    want.shift.y
                } else {
                    far * want.way.y
                },
            );
            let there = by(own, slid);
            if bound == Bound::Sheet && !self.inside(there) {
                return None;
            }
            if self.clear(there) {
                return Some((far - start, slid));
            }
            far += STEP * self.unit;
        }
        None
    }

    fn free(&self, own: Area, near: Option<Area>) -> Option<P2> {
        let limit = self.limit?;
        let goal = near.unwrap_or(limit).middle();
        let step = 2.0 * STEP * self.unit;
        let edge = (CLEAR + 1.0) * self.unit;
        let mut best: Option<(f64, P2)> = None;
        let mut y = limit.low.y + edge;
        while y + own.high() < limit.high.y {
            let mut x = limit.low.x + edge;
            while x + own.wide() < limit.high.x {
                let shift = P2::new(x - own.low.x, y - own.low.y);
                let there = by(own, shift);
                let far = there.middle().to(goal);
                if best.is_none_or(|old| far < old.0) && self.inside(there) && self.clear(there) {
                    best = Some((far, shift));
                }
                x += step;
            }
            y += step;
        }
        best.map(|(_, shift)| shift)
    }
}

pub(super) fn found(
    field: &Field,
    frame: &dyn Fn(usize) -> Option<Area>,
    (own, first): (Area, Option<Area>),
    wants: &[Want],
    at: Option<P2>,
) -> Spot {
    if let Some(at) = at {
        let shift = P2::new(at.x - own.low.x, at.y - own.low.y);
        let mut word = "where you asked".to_owned();
        if !field.clear(by(own, shift)) {
            word.push_str(", over other lines");
        }
        return Spot {
            turn: 0,
            shift,
            word,
        };
    }
    let least = wants.iter().map(|want| want.turn).min();
    let wants: Vec<&Want> = wants
        .iter()
        .filter(|want| Some(want.turn) == least)
        .collect();
    let slid = |bound: Bound| {
        let all = wants.iter().filter_map(|want| {
            let (far, shift) = field.slide(frame(want.turn)?, want, bound)?;
            Some((far, shift, *want))
        });
        all.min_by(|a, b| a.0.total_cmp(&b.0))
    };
    let spot = |(_, shift, want): (f64, P2, &Want), word: &str| Spot {
        turn: want.turn,
        shift,
        word: format!("in line, {}{word}", want.word),
    };
    if let Some(found) = slid(Bound::Sheet) {
        return spot(found, "");
    }
    if let Some(shift) = field.free(own, first) {
        let word = if wants.is_empty() {
            "in free space"
        } else {
            "in free space but NOT in line, because there is no room in line"
        };
        return Spot {
            turn: 0,
            shift,
            word: word.to_owned(),
        };
    }
    let over = if field.limit.is_some() {
        "; the sheet has no free space for it, so it stands OUTSIDE the frame"
    } else {
        ""
    };
    if let Some(found) = slid(Bound::None) {
        return spot(found, over);
    }
    let whole = field.whole().into_iter().chain(field.limit);
    let shift = whole.reduce(Area::joined).map_or_else(
        || P2::new(-own.low.x, -own.low.y),
        |whole| {
            P2::new(
                GAP.mul_add(field.unit, whole.high.x) - own.low.x,
                whole.low.y - own.low.y,
            )
        },
    );
    Spot {
        turn: 0,
        shift,
        word: format!("beside all else{over}"),
    }
}
