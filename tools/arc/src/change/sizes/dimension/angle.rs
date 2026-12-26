use std::f64::consts::FRAC_PI_2;

use acadrust::entities::{Dimension, DimensionAngular3Pt};

use super::ARROW;
use super::Bow;
use super::Done;
use super::Picture;
use super::flat;
use super::readable;
use super::spoken;

fn past(from: f64, to: f64) -> f64 {
    (to - from).rem_euclid(360.0)
}

pub(super) struct Wedge {
    r: f64,
    start: f64,
    sweep: f64,
}

pub(super) fn six(p: &[f64]) -> Done<[f64; 6]> {
    match p {
        [a, b, c, d, e, f] if p.iter().all(|value| value.is_finite()) => {
            Ok([*a, *b, *c, *d, *e, *f])
        }
        _ => Err("an angular dimension takes a vertex and two points".to_owned()),
    }
}

fn wedge([vx, vy, ax, ay, bx, by]: [f64; 6], at: [f64; 2]) -> Done<Wedge> {
    let turn = |x: f64, y: f64| (y - vy).atan2(x - vx).to_degrees();
    let away = |x: f64, y: f64| (x - vx).hypot(y - vy) > 1e-9;
    if !away(ax, ay) || !away(bx, by) || !away(at[0], at[1]) {
        return Err("an angle needs points away from its vertex".to_owned());
    }
    let (a, b, own) = (turn(ax, ay), turn(bx, by), turn(at[0], at[1]));
    let r = (at[0] - vx).hypot(at[1] - vy);
    let sweep = past(a, b);
    let (start, sweep) = if past(a, own) <= sweep {
        (a, sweep)
    } else {
        (b, 360.0 - sweep)
    };
    if sweep <= 1e-9 {
        return Err("these points give no angle".to_owned());
    }
    Ok(Wedge { r, start, sweep })
}

pub(super) fn picture(p: [f64; 6], at: [f64; 2], k: f64) -> Done<Picture> {
    let Wedge { r, start, sweep } = wedge(p, at)?;
    let [vx, vy, ax, ay, bx, by] = p;
    let on = |turn: f64| {
        let (sin, cos) = turn.to_radians().sin_cos();
        [r.mul_add(cos, vx), r.mul_add(sin, vy)]
    };
    let mut out = Picture::new(k);
    for [x, y] in [[ax, ay], [bx, by]] {
        out.reach([x, y], on((y - vy).atan2(x - vx).to_degrees()));
    }
    let end = start + sweep;
    out.bow = Some(Bow {
        centre: [vx, vy],
        r,
        angles: [start, end],
    });
    let lean = ARROW * k / (2.0 * r);
    let first = start.to_radians() + FRAC_PI_2 + lean;
    let last = end.to_radians() - FRAC_PI_2 - lean;
    out.arrow(on(start), first.cos(), first.sin());
    out.arrow(on(end), last.cos(), last.sin());
    let middle = start + sweep / 2.0;
    out.above(on(middle), readable(middle - 90.0));
    out.value = sweep.to_radians();
    out.words = format!("{}°", spoken(sweep, ""));
    Ok(out)
}

pub(super) fn entity([vx, vy, ax, ay, bx, by]: [f64; 6], at: [f64; 2]) -> Dimension {
    let mut own = DimensionAngular3Pt::new(flat(vx, vy), flat(ax, ay), flat(bx, by));
    own.definition_point = flat(at[0], at[1]);
    Dimension::Angular3Pt(own)
}
