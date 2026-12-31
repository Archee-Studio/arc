use crate::ink::flat::{Box2, Ink, P2, bounds};
use crate::ink::paper::{Anchor, Item, Words};
use crate::layout::plan::{extent, span};
use crate::project::part::ring::Side;

const FLAT: f64 = 0.45;
const LEAN: f64 = 150.0;
const UPRIGHT: f64 = 0.866;
const STEEP: f64 = 1200.0;
const LONG: f64 = 70.0;
const FAR: f64 = 4.0;

const BINS: usize = 100;
const BODY: usize = 40;
const ROOM: f64 = 4.0;

type Seg = (P2, P2);

pub(crate) fn body(side: Side, area: Box2, outlines: &[Seg]) -> f64 {
    let up = if side == Side::Top { 1.0 } else { -1.0 };
    let wide = area.high.x - area.low.x;
    let count = u32::try_from(BINS).map_or(1.0, f64::from);
    let mut tops: Vec<f64> = (0..BINS)
        .map(|bin| {
            let bin = u32::try_from(bin).map_or(0.0, f64::from);
            let x = ((bin + 0.5) / count).mul_add(wide, area.low.x);
            outlines
                .iter()
                .filter(|(a, b)| a.x.min(b.x) <= x && x <= a.x.max(b.x))
                .map(|(a, b)| {
                    let long = b.x - a.x;
                    if long.abs() < 1e-9 {
                        up * a.y
                    } else {
                        up * (b.y - a.y).mul_add((x - a.x) / long, a.y)
                    }
                })
                .fold(f64::MIN, f64::max)
        })
        .collect();
    tops.sort_by(|a, b| b.total_cmp(a));
    up * tops.get(BODY).copied().unwrap_or(f64::MIN)
}

pub(crate) fn clipped((a, b): Seg, area: Box2, level: bool) -> Option<Seg> {
    let (from, to, low, high) = if level {
        (a.y, b.y, area.low.y, area.high.y)
    } else {
        (a.x, b.x, area.low.x, area.high.x)
    };
    if from.max(to) <= low || from.min(to) >= high {
        return None;
    }
    let by = to - from;
    if by.abs() < 1e-9 {
        return Some((a, b));
    }
    let (s, t) = ((low - from) / by, (high - from) / by);
    let at = |s: f64| {
        let s = s.clamp(0.0, 1.0);
        P2::new((b.x - a.x).mul_add(s, a.x), (b.y - a.y).mul_add(s, a.y))
    };
    Some((at(s), at(t)))
}

pub(crate) fn title(items: &[Item], area: Box2, text: &str, height: f64) -> P2 {
    let middle = f64::midpoint(area.low.x, area.high.x);
    let at = P2::new(middle, area.high.y);
    let own = span(&Words {
        at,
        text: text.to_owned(),
        height,
        turn: 0.0,
        anchor: Anchor::Middle,
        ink: Ink::Text,
    });
    let below = items.iter().filter_map(|item| match item {
        Item::Stroke(own) => bounds(std::slice::from_ref(own)),
        _ => extent(std::slice::from_ref(item)),
    });
    let below = below.filter(|item| item.low.x < own.high.x + ROOM && item.high.x > own.low.x - ROOM);
    let top = below.map(|item| item.high.y).fold(area.high.y, f64::max);
    P2::new(middle, top + ROOM)
}

pub(crate) fn lean(side: Side, lead: (P2, P2)) -> f64 {
    let way = lead.0.way(lead.1);
    let steep = if matches!(side, Side::Top | Side::Bottom) { way.y } else { way.x };
    let past = (lead.0.to(lead.1) - LONG).max(0.0);
    let flat = LEAN * (FLAT - steep.abs()).max(0.0);
    STEEP.mul_add((steep.abs() - UPRIGHT).max(0.0), FAR.mul_add(past, flat))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flat_and_upright_leaders_pay_strong_penalties() {
        let top_good = lean(Side::Top, (P2::new(0.0, 0.0), P2::new(10.0, 14.0)));
        let top_flat = lean(Side::Top, (P2::new(0.0, 0.0), P2::new(20.0, 4.0)));
        let top_steep = lean(Side::Top, (P2::new(0.0, 0.0), P2::new(2.0, 20.0)));
        assert!(top_flat > top_good + 30.0, "{top_flat} vs {top_good}");
        assert!(top_steep > top_good + 50.0, "{top_steep} vs {top_good}");
    }
}
