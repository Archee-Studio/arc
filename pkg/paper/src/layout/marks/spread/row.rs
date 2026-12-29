pub(crate) use crate::layout::check::clash::Page;
pub(crate) use crate::ink::flat::P2;
pub(crate) use crate::ink::paper::{Item, wide};
use crate::layout::marks::item::Shape;
use crate::layout::marks::pick;
use crate::layout::marks::pick::Pick;
use crate::layout::marks::spread::Desk;

pub(crate) struct Row {
    item: usize,
    side: usize,
    lane: usize,
    reach: (f64, f64),
}

struct Seat {
    cost: f64,
    item: Item,
    side: usize,
    lane: usize,
    reach: (f64, f64),
}

struct Bar {
    ends: (P2, P2),
    gaps: (f64, f64),
    way: P2,
    width: f64,
    label: String,
    span: (f64, f64),
}

impl Bar {
    fn spill(&self) -> bool {
        self.width + 1.0 > self.span.1 - self.span.0
    }
}

impl Desk<'_> {
    pub(crate) fn level(&self, (upright, far): (bool, bool), lane: usize, away: f64) -> f64 {
        let deep = (0..lane).fold(self.style.gap + away, |sum, _| sum + self.style.pitch);
        match (upright, far) {
            (true, true) => self.area.high.x + deep,
            (true, false) => self.area.low.x - deep,
            (false, true) => self.area.high.y + deep,
            (false, false) => self.area.low.y - deep,
        }
    }

    pub(crate) fn length(&mut self, pick: &Pick) -> Option<Row> {
        let pick::Shape::Along {
            a,
            b,
            gaps,
            upright,
            far,
        } = pick.shape
        else {
            return None;
        };
        let (p, q) = (self.go(a), self.go(b));
        let way = if upright {
            P2::new(0.0, 1.0)
        } else {
            P2::new(1.0, 0.0)
        };
        if pick.hold.ordinate {
            self.ordinate(pick, (a, gaps.0), (b, gaps.1), (upright, far));
            return None;
        }
        let label = self.label(pick);
        let bar = Bar {
            ends: (p, q),
            gaps,
            way,
            width: wide(&label, self.style.text),
            label,
            span: (p.dot(way), q.dot(way)),
        };
        let spots: &[f64] = if bar.spill() {
            &[1.0, -1.0]
        } else {
            &[0.0, 1.0, -1.0]
        };
        let sides: &[bool] = if pick.hold.side.is_some() {
            &[far]
        } else {
            &[far, !far]
        };
        let mut found: Option<Seat> = None;
        for &beyond in sides {
            for &spot in spots {
                let mut seat = self.seat(pick, &bar, (upright, beyond), spot);
                seat.cost += if beyond == far { 0.0 } else { 3.0 };
                if found
                    .as_ref()
                    .is_none_or(|known| seat.cost < known.cost - 1e-9)
                {
                    found = Some(seat);
                }
            }
        }
        let Seat {
            item,
            side,
            lane,
            reach,
            ..
        } = found?;
        if let Some(lanes) = self
            .lanes
            .get_mut(side)
            .filter(|_| pick.hold.through.is_none())
        {
            while lanes.len() <= lane {
                lanes.push(Vec::new());
            }
            if let Some(lane) = lanes.get_mut(lane) {
                lane.push(reach);
            }
        }
        self.page.add(&item);
        self.items.push(item);
        Some(Row {
            item: self.items.len() - 1,
            side,
            lane,
            reach,
        })
    }

    fn lane(&self, pick: &Pick, side: usize, reach: (f64, f64)) -> usize {
        if let Some(row) = pick.hold.row {
            return row - 1;
        }
        let lanes = self.lanes.get(side).map_or(&[][..], Vec::as_slice);
        let free = |lane: &Vec<(f64, f64)>| {
            lane.iter()
                .all(|(a, b)| reach.0 > b - 0.2 || reach.1 < a + 0.2)
        };
        let mut lane = lanes.len();
        while lane > 0 && lanes.get(lane - 1).is_some_and(free) {
            lane -= 1;
        }
        lane
    }

    fn seat(&self, pick: &Pick, bar: &Bar, (upright, beyond): (bool, bool), spot: f64) -> Seat {
        let ((p, q), (low, high), way) = (bar.ends, bar.span, bar.way);
        let tail = 2.0f64.mul_add(self.style.arrow, bar.width + 2.0);
        let reach = match spot {
            by if by > 0.0 => (low, high + tail),
            by if by < 0.0 => (low - tail, high),
            _ => (low, high),
        };
        let side = usize::from(upright) * 2 + usize::from(beyond);
        let lane = self.lane(pick, side, reach);
        let level = match pick.hold.through {
            Some(through) => {
                let through = self.go(through);
                let at = if upright { through.x } else { through.y };
                let away = pick.hold.shift.1;
                if beyond { at + away } else { at - away }
            }
            None => self.level((upright, beyond), lane, pick.hold.shift.1),
        };
        let seat = |p: P2| {
            if upright {
                P2::new(level, p.y)
            } else {
                P2::new(p.x, level)
            }
        };
        let start = |p: P2, gap: f64| {
            let end = seat(p);
            let by = if gap < 0.0 {
                0.0
            } else {
                gap.mul_add(self.scale, 3.0)
            };
            p.along(p.way(end), by.min((p.to(end) - 2.0).max(0.0)))
        };
        let shape = Shape::Length {
            ends: (p, q),
            starts: (start(p, bar.gaps.0), start(q, bar.gaps.1)),
            way,
            line: seat(p),
        };
        let up = if upright {
            P2::new(-1.0, 0.0)
        } else {
            P2::new(0.0, 1.0)
        };
        let rise = self.style.text / 2.0 + 1.0;
        let mut given = self.given(shape, bar.label.clone(), pick.value);
        given.layer.clone_from(&pick.hold.layer);
        if spot != 0.0 {
            let side = if spot > 0.0 { seat(q) } else { seat(p) };
            let half = 2.0f64.mul_add(self.style.arrow, 1.0);
            let by = spot * bar.width.mul_add(0.5, half);
            given.text = Some(side.along(way, by).along(up, rise));
        }
        self.slide(&mut given, pick, (seat(p), seat(q)), way);
        let mut item = given.item(&self.frame);
        let mut own = self.cost(&item);
        let free = 0.5f64.mul_add(high - low - bar.width, -1.0);
        if spot == 0.0 && own > 4.0 && free >= 1.0 && pick.hold.shift.0.abs() < 1e-9 {
            let middle = seat(p).mix(seat(q), 0.5).along(up, rise);
            for share in [0.5, -0.5, 1.0, -1.0] {
                given.text = Some(middle.along(way, share * free));
                let next = given.item(&self.frame);
                let cost = self.cost(&next) + 1.0;
                if cost < own - 1e-9 {
                    (item, own) = (next, cost);
                }
            }
        }
        let long = p.to(seat(p)) + q.to(seat(q));
        let outer = if bar.spill() || spot == 0.0 { 0.0 } else { 5.0 };
        Seat {
            cost: 0.08f64.mul_add(long, own + outer),
            item,
            side,
            lane,
            reach,
        }
    }

    pub(crate) fn mend(&mut self, pick: &Pick, row: Row, others: &[Item]) {
        let mut page = Page::default();
        let rest = self.items.iter().enumerate();
        let rest = rest
            .filter(|(index, _)| *index != row.item)
            .map(|(_, item)| item);
        for item in others.iter().chain(rest) {
            page.add(item);
        }
        let Some(item) = self.items.get(row.item).cloned() else {
            return;
        };
        let mut own = Page::default();
        own.add(&item);
        let struck = |rule| {
            own.plates
                .iter()
                .any(|plate| plate.span(rule, 0.0).is_some())
        };
        if !page.rules.iter().any(struck) {
            return;
        }
        self.page = page;
        let lanes = self.lanes.get_mut(row.side);
        if let Some(lane) = lanes.and_then(|lanes| lanes.get_mut(row.lane)) {
            lane.retain(|reach| *reach != row.reach);
        }
        if self.length(pick).is_some() {
            self.items.swap_remove(row.item);
        }
    }
}
