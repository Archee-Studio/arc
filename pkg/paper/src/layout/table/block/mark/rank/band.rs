use crate::ink::flat::{Box2, P2};
use crate::layout::check::clash::Plate;
use crate::project::part::ring::{Form, Side};

pub(super) const DIM_CLEAR: f64 = 4.0;
const EDGE_SLACK: f64 = 0.5;
const SPAN_SLACK: f64 = 1.0;

pub(super) fn touches_side_band(side: Side, area: Box2, (a, b): (P2, P2)) -> bool {
    match side {
        Side::Top => {
            a.x.max(b.x) >= area.low.x - SPAN_SLACK
                && a.x.min(b.x) <= area.high.x + SPAN_SLACK
                && a.y.max(b.y) >= area.high.y - EDGE_SLACK
        }
        Side::Bottom => {
            a.x.max(b.x) >= area.low.x - SPAN_SLACK
                && a.x.min(b.x) <= area.high.x + SPAN_SLACK
                && a.y.min(b.y) <= area.low.y + EDGE_SLACK
        }
        Side::Left => {
            a.y.max(b.y) >= area.low.y - SPAN_SLACK
                && a.y.min(b.y) <= area.high.y + SPAN_SLACK
                && a.x.min(b.x) <= area.low.x + EDGE_SLACK
        }
        Side::Right => {
            a.y.max(b.y) >= area.low.y - SPAN_SLACK
                && a.y.min(b.y) <= area.high.y + SPAN_SLACK
                && a.x.max(b.x) >= area.high.x - EDGE_SLACK
        }
    }
}

pub(super) fn box_in_side_band(side: Side, area: Box2, b: Box2) -> bool {
    match side {
        Side::Top => {
            b.high.x >= area.low.x - SPAN_SLACK
                && b.low.x <= area.high.x + SPAN_SLACK
                && b.high.y >= area.high.y - EDGE_SLACK
        }
        Side::Bottom => {
            b.high.x >= area.low.x - SPAN_SLACK
                && b.low.x <= area.high.x + SPAN_SLACK
                && b.low.y <= area.low.y + EDGE_SLACK
        }
        Side::Left => {
            b.high.y >= area.low.y - SPAN_SLACK
                && b.low.y <= area.high.y + SPAN_SLACK
                && b.low.x <= area.low.x + EDGE_SLACK
        }
        Side::Right => {
            b.high.y >= area.low.y - SPAN_SLACK
                && b.low.y <= area.high.y + SPAN_SLACK
                && b.high.x >= area.high.x - EDGE_SLACK
        }
    }
}

pub(super) fn outer_rail(
    side: Side,
    area: Box2,
    form: Form,
    dims: &[(P2, P2)],
    texts: &[Plate],
) -> f64 {
    let base = match side {
        Side::Top => area.high.y + form.out(side),
        Side::Bottom => area.low.y - form.out(side),
        Side::Left => area.low.x - form.out(side),
        Side::Right => area.high.x + form.out(side),
    };
    let pad = DIM_CLEAR + form.half();
    let mut rail = base;
    for &(a, b) in dims {
        if !touches_side_band(side, area, (a, b)) {
            continue;
        }
        rail = match side {
            Side::Top => rail.max(a.y.max(b.y) + pad),
            Side::Bottom => rail.min(a.y.min(b.y) - pad),
            Side::Left => rail.min(a.x.min(b.x) - pad),
            Side::Right => rail.max(a.x.max(b.x) + pad),
        };
    }
    for plate in texts {
        let b = plate.bounds();
        if !box_in_side_band(side, area, b) {
            continue;
        }
        rail = match side {
            Side::Top => rail.max(b.high.y + pad),
            Side::Bottom => rail.min(b.low.y - pad),
            Side::Left => rail.min(b.low.x - pad),
            Side::Right => rail.max(b.high.x + pad),
        };
    }
    rail
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ink::flat::Ink;
    use crate::ink::norm::Number;
    use crate::ink::paper::{Anchor, Words};
    use crate::project::part::ring::Stand;

    #[test]
    fn outer_rail_clears_dims_and_text_plates_on_all_four_sides() {
        let area = Box2 {
            low: P2::new(50.0, 50.0),
            high: P2::new(150.0, 110.0),
        };
        let form = Form::new(Stand::Circle, Number::USUAL);
        let dims = [
            (P2::new(50.0, 32.0), P2::new(150.0, 32.0)),
            (P2::new(60.0, 128.0), P2::new(90.0, 128.0)),
            (P2::new(34.0, 55.0), P2::new(34.0, 100.0)),
            (P2::new(168.0, 60.0), P2::new(168.0, 95.0)),
        ];
        let words = Words {
            at: P2::new(100.0, 26.0),
            text: "250".to_owned(),
            height: 3.5,
            turn: 0.0,
            anchor: Anchor::Middle,
            ink: Ink::Dim,
        };
        let plate = Plate::new(&words);
        let pb = plate.bounds();
        let top = outer_rail(Side::Top, area, form, &dims, std::slice::from_ref(&plate));
        let bottom = outer_rail(Side::Bottom, area, form, &dims, std::slice::from_ref(&plate));
        let left = outer_rail(Side::Left, area, form, &dims, &[]);
        let right = outer_rail(Side::Right, area, form, &dims, &[]);
        assert!(top - form.half() >= 128.0 + DIM_CLEAR - 1e-6);
        assert!(pb.low.y - (bottom + form.half()) >= DIM_CLEAR - 1e-6);
        assert!(34.0 - (left + form.half()) >= DIM_CLEAR - 1e-6);
        assert!(right - form.half() >= 168.0 + DIM_CLEAR - 1e-6);
    }
}
