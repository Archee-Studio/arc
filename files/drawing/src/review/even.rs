use arc_cad::Ink;

use super::look::{Axis, CLOSE, Look, same, shared};
use super::place::Web;

pub(super) fn lined(look: &Look<'_>, axis: Axis, level: f64) -> bool {
    look.lines.iter().any(|(ink, path)| {
        *ink == Ink::Center
            && same(axis.of(path.at(0.0)), level)
            && same(axis.of(path.at(1.0)), level)
    })
}

pub(super) fn edges(look: &Look<'_>, axis: Axis, web: &mut Web) {
    let wide = look.span(axis);
    let walls = look.walls(axis);
    let bold = walls.iter().filter(|wall| wall.ink == Ink::Outline);
    for one in bold.clone().filter(|wall| wall.at < wide / 2.0) {
        let twin = bold.clone().any(|two| {
            same(one.at, wide - two.at) && same(one.low, two.low) && same(one.high, two.high)
        });
        if twin {
            web.tie(one.at, wide - one.at);
        }
    }
}

pub(super) fn carried(
    looks: &[Look<'_>],
    index: usize,
    axis: Axis,
    tied: &dyn Fn(usize) -> bool,
) -> bool {
    let Some(own) = looks.get(index).filter(|own| own.cut()) else {
        return false;
    };
    let across = axis.other();
    looks.iter().enumerate().any(|(other, look)| {
        let alike = (own.seen.scale / look.seen.scale - 1.0).abs() < 1e-6;
        if other == index || !alike || look.span(axis) < own.span(axis) - CLOSE {
            return false;
        }
        let (one, two) = (own.seen.view.area, look.seen.view.area);
        let slack = CLOSE / own.seen.scale;
        let clear =
            across.of(one.low) > across.of(two.high) || across.of(two.low) > across.of(one.high);
        let under = clear
            && axis.of(one.low) > axis.of(two.low) - slack
            && axis.of(one.high) < axis.of(two.high) + slack;
        let turned = shared(own, look, across).is_some();
        let inside = !turned && look.span(across) > own.span(across) - CLOSE;
        (under || inside) && tied(other)
    })
}
