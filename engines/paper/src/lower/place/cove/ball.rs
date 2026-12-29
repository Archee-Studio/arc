use std::f64::consts::{FRAC_PI_2, PI};

use arc_kernel::solid::{Outline, Pose, Shape, V3, Vertex};

use super::fill::Fill;

const SAME: f64 = 1e-4;

#[derive(Clone, Copy, Debug)]
pub(super) struct Bar {
    pub(super) from: V3,
    pub(super) to: V3,
    pub(super) r: f64,
}

#[derive(Clone, Copy, Debug)]
struct Tip {
    at: V3,
    way: V3,
    r: f64,
}

fn tips(bars: &[Bar]) -> Vec<Tip> {
    let long = bars
        .iter()
        .filter(|bar| (bar.to - bar.from).size() > bar.r - SAME);
    long.flat_map(|bar| {
        let way = (bar.to - bar.from).unit();
        let tip = |at: V3, way: V3| Tip { at, way, r: bar.r };
        [tip(bar.from, way), tip(bar.to, -way)]
    })
    .collect()
}

fn ball(one: &Tip, two: &Tip, up: &Tip) -> Fill {
    let r = one.r;
    let vertex = |x: f64, y: f64, bulge: f64| Vertex { x, y, bulge };
    let from = if one.way.cross(two.way).dot(up.way) > 0.0 {
        -one.way
    } else {
        -two.way
    };
    Fill {
        shape: Shape::Turn {
            outline: Outline {
                vertices: vec![
                    vertex(0.0, 0.0, 0.0),
                    vertex(0.0, r, 0.0),
                    vertex(r, r, (PI / 8.0).tan()),
                ],
            },
            sweep: FRAC_PI_2,
        },
        pose: Pose::new(one.at + (one.way + two.way) * r, up.way, from),
    }
}

pub(super) fn balls(bars: &[Bar]) -> Vec<Fill> {
    let tips = tips(bars);
    let meets = |a: &Tip, b: &Tip| {
        (a.at - b.at).size() < SAME && a.way.dot(b.way).abs() < 1e-6 && (a.r - b.r).abs() < 1e-9
    };
    let mut out = Vec::new();
    for (index, one) in tips.iter().enumerate() {
        let rest = tips.get(index + 1..).unwrap_or_default();
        for (step, two) in rest.iter().enumerate().filter(|(_, two)| meets(one, two)) {
            let more = rest.get(step + 1..).unwrap_or_default();
            let third = more.iter().find(|up| meets(one, up) && meets(two, up));
            out.extend(third.map(|up| ball(one, two, up)));
        }
    }
    out
}
