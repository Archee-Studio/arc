use super::{Side, gap};
use crate::TALL;
use crate::flat::{Box2, P2};
use crate::norm::{Number, ROW, ROW_LEAST};

const ASCENT: f64 = 1.075;
const DESCENT: f64 = 0.320;
const SHELF_PITCH: f64 = 1.95;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::sheet) enum Stand {
    Shelf,
    Circle,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::sheet) struct Form {
    pub(in crate::sheet) stand: Stand,
    pub(in crate::sheet) rule: Number,
    height: f64,
    more: f64,
    pub(super) narrow: bool,
    pub(super) short: bool,
}

impl Form {
    pub(in crate::sheet) fn tall(self, height: f64) -> Self {
        match self.stand {
            Stand::Shelf => Self { height, ..self },
            Stand::Circle => self,
        }
    }

    pub(in crate::sheet) const fn new(stand: Stand, rule: Number) -> Self {
        Self {
            stand,
            rule,
            height: rule.size,
            more: 0.0,
            narrow: false,
            short: false,
        }
    }

    pub(in crate::sheet) const fn narrow(self) -> Self {
        Self {
            narrow: true,
            ..self
        }
    }

    pub(in crate::sheet) const fn short(self) -> Self {
        Self {
            short: true,
            ..self
        }
    }

    pub(in crate::sheet) const fn bits(self) -> ([u64; 11], u8, bool, bool) {
        let r = self.rule;
        let stand = match self.stand {
            Stand::Shelf => 0,
            Stand::Circle => 1,
        };
        (
            [
                r.size.to_bits(),
                r.small.to_bits(),
                r.under.to_bits(),
                r.step.to_bits(),
                r.widest.to_bits(),
                r.least.to_bits(),
                r.shelf.to_bits(),
                r.gap.to_bits(),
                r.circle.to_bits(),
                self.height.to_bits(),
                self.more.to_bits(),
            ],
            stand,
            self.narrow,
            self.short,
        )
    }

    pub(super) fn many(self, count: usize) -> Self {
        let more = (1..count).fold(0.0, |sum, _| sum + 1.0);
        Self { more, ..self }
    }

    fn shelf_low(self) -> f64 {
        let size = self.height * TALL;
        DESCENT.mul_add(size, -self.rule.gap).max(0.8)
    }

    fn shelf_high(self) -> f64 {
        let size = self.height * TALL;
        let base = self.rule.gap + self.height + 0.8;
        ASCENT.mul_add(size, self.rule.gap).max(base)
    }

    pub(in crate::sheet) fn pitch(self) -> f64 {
        match self.stand {
            Stand::Shelf => {
                let compact = self.height * SHELF_PITCH;
                2.0f64.mul_add(self.rule.gap, self.height).max(compact)
            }
            Stand::Circle => self.rule.circle,
        }
    }

    pub(super) fn deep(self) -> f64 {
        self.more * self.pitch()
    }

    pub(in crate::sheet) const fn height(self) -> f64 {
        self.height
    }

    pub(in crate::sheet) fn half(self) -> f64 {
        match self.stand {
            Stand::Shelf => self.rule.shelf * self.height / 2.0,
            Stand::Circle => self.rule.circle / 2.0,
        }
    }

    pub(super) fn out(self, side: Side) -> f64 {
        let base = if self.short { ROW_LEAST } else { ROW };
        match (self.stand, side) {
            (Stand::Circle, _) | (Stand::Shelf, Side::Left | Side::Right) => base + self.half(),
            (Stand::Shelf, Side::Top) => base,
            (Stand::Shelf, Side::Bottom) => base + self.rule.gap + self.height,
        }
    }

    pub(in crate::sheet) fn end(self, center: P2, tip: P2) -> P2 {
        match self.stand {
            Stand::Circle => center.along(center.way(tip), self.half()),
            Stand::Shelf if tip.x < center.x => center.shift(-self.half(), 0.0),
            Stand::Shelf => center.shift(self.half(), 0.0),
        }
    }

    pub(super) fn lean(self, side: Side) -> f64 {
        match self.stand {
            Stand::Shelf if side.level() => -1.2 * self.half(),
            _ => 0.0,
        }
    }

    pub(super) fn near(self, leader: (P2, P2), center: P2, side: Side) -> bool {
        match self.stand {
            Stand::Circle if self.more <= 0.0 => gap(leader, center) < self.half() + 0.8,
            _ => inside(leader, self.space(center, side)),
        }
    }

    pub(super) fn struck(self, leader: (P2, P2), center: P2, side: Side) -> bool {
        match self.stand {
            Stand::Circle => gap(leader, center) < self.half() || self.own(leader, center, side),
            Stand::Shelf => self.own(leader, center, side),
        }
    }

    pub(super) fn space(self, center: P2, side: Side) -> Box2 {
        let (up, down) = match side {
            Side::Top => (self.deep(), 0.0),
            _ => (0.0, self.deep()),
        };
        let wide = self.half() + 0.8;
        let (low, high) = match self.stand {
            Stand::Circle => (wide, wide),
            Stand::Shelf => (self.shelf_low(), self.shelf_high()),
        };
        Box2 {
            low: center.shift(-wide, -low - down),
            high: center.shift(wide, high + up),
        }
    }

    pub(super) fn own(self, leader: (P2, P2), center: P2, side: Side) -> bool {
        if self.stand == Stand::Circle {
            if self.more <= 0.0 {
                return false;
            }
            let dir = if side == Side::Top { 1.0 } else { -1.0 };
            let pitch = self.pitch();
            let radius = (self.half() - 0.1).max(0.0);
            let mut step = 1.0_f64;
            while step <= self.more + 0.5 {
                if gap(leader, center.shift(0.0, dir * step * pitch)) < radius {
                    return true;
                }
                step += 1.0;
            }
            return false;
        }
        let (up, down) = match side {
            Side::Top => (self.deep(), 0.0),
            _ => (0.0, self.deep()),
        };
        let wide = self.half() - 0.1;
        let low = center.shift(-wide, 0.3 - down);
        let high = center.shift(wide, self.rule.gap + self.height + 0.5 + up);
        inside(leader, Box2 { low, high })
    }
}

fn inside((a, b): (P2, P2), area: Box2) -> bool {
    let past = |from: f64, to: f64, low: f64, high: f64| from.max(to) < low || from.min(to) > high;
    if past(a.x, b.x, area.low.x, area.high.x) || past(a.y, b.y, area.low.y, area.high.y) {
        return false;
    }
    let mut span = (0.0_f64, 1.0_f64);
    for (from, by, low, high) in [
        (a.x, b.x - a.x, area.low.x, area.high.x),
        (a.y, b.y - a.y, area.low.y, area.high.y),
    ] {
        if by.abs() < 1e-9 {
            if from < low || from > high {
                return false;
            }
            continue;
        }
        let (s, t) = ((low - from) / by, (high - from) / by);
        span = (span.0.max(s.min(t)), span.1.min(s.max(t)));
    }
    span.0 < span.1
}

#[cfg(test)]
#[path = "form.test.rs"]
mod tests;
