use std::f64::consts::{FRAC_PI_2, PI};

use arc_kernel::solid::{Outline, Pose, Shape, V3, Vertex};

use super::fill::Fill;

const SAME: f64 = 1e-4;

#[derive(Clone, Copy, Debug)]
pub(super) struct Bar {
    pub(super) from: V3,
    pub(super) to: V3,
    pub(super) sides: [V3; 2],
    pub(super) r: f64,
}

#[derive(Clone, Copy, Debug)]
struct Tip {
    at: V3,
    way: V3,
    sides: [V3; 2],
    r: f64,
}

fn tips(bars: &[Bar]) -> Vec<(usize, Tip)> {
    let long = bars
        .iter()
        .enumerate()
        .filter(|(_, bar)| (bar.to - bar.from).size() > bar.r - SAME);
    long.flat_map(|(index, bar)| {
        let way = (bar.to - bar.from).unit();
        let tip = |at: V3, way: V3| {
            (
                index,
                Tip {
                    at,
                    way,
                    sides: bar.sides,
                    r: bar.r,
                },
            )
        };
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
    let shape = Shape::Turn {
        outline: Outline {
            vertices: vec![
                vertex(0.0, 0.0, 0.0),
                vertex(0.0, r, 0.0),
                vertex(r, r, (PI / 8.0).tan()),
            ],
        },
        sweep: FRAC_PI_2,
    };
    Fill::new(
        shape,
        Pose::new(one.at + (one.way + two.way) * r, up.way, from),
    )
}

fn elbow(one: &Tip, two: &Tip, up: &Tip) -> Fill {
    let (r, wide) = (one.r, up.r);
    let vertex = |x: f64, y: f64, bulge: f64| Vertex { x, y, bulge };
    let from = if one.way.cross(two.way).dot(up.way) > 0.0 {
        -one.way
    } else {
        -two.way
    };
    let shape = Shape::Turn {
        outline: Outline {
            vertices: vec![
                vertex(0.0, wide, 0.0),
                vertex(0.0, wide - r, -(PI / 8.0).tan()),
                vertex(r, wide, 0.0),
            ],
        },
        sweep: FRAC_PI_2,
    };
    let center = one.at + (one.way + two.way) * wide;
    Fill::new(shape, Pose::new(center, up.way, from))
}

fn passing(bars: &[Bar], one: &Tip, two: &Tip) -> Option<(usize, Tip)> {
    let mut sides = one.sides.into_iter();
    let way = sides.find(|side| side.dot(two.way).abs() < 1e-6)?;
    let each = bars.iter().enumerate();
    let mut met = each.filter(|(_, bar)| {
        let (long, from) = ((bar.to - bar.from).size(), one.at - bar.from);
        let along = (bar.to - bar.from).unit();
        let at = from.dot(along);
        let past = at > bar.r && at < long - bar.r;
        past && (from - along * at).size() < SAME && along.cross(way).size() < 1e-6
    });
    let (index, bar) = met.next()?;
    let tip = Tip {
        at: one.at,
        way,
        sides: bar.sides,
        r: bar.r,
    };
    Some((index, tip))
}

fn threes(bars: &[Bar]) -> Vec<[(usize, Tip); 3]> {
    let tips = tips(bars);
    let meets = |a: &Tip, b: &Tip| (a.at - b.at).size() < SAME && a.way.dot(b.way).abs() < 1e-6;
    let mut out = Vec::new();
    for (index, one) in tips.iter().enumerate() {
        let rest = tips.get(index + 1..).unwrap_or_default();
        for (step, two) in rest.iter().enumerate() {
            if !meets(&one.1, &two.1) {
                continue;
            }
            let more = rest.get(step + 1..).unwrap_or_default();
            let mut third = more.iter().copied();
            let third = third.find(|up| meets(&one.1, &up.1) && meets(&two.1, &up.1));
            let third = third.or_else(|| passing(bars, &one.1, &two.1));
            out.extend(third.map(|up| [*one, *two, up]));
        }
    }
    out
}

fn sorted(three: &[(usize, Tip); 3]) -> [(usize, Tip); 3] {
    let mut three = *three;
    three.sort_by(|(_, a), (_, b)| a.r.total_cmp(&b.r));
    three
}

fn paired([(_, one), (_, two), _]: &[(usize, Tip); 3]) -> bool {
    (one.r - two.r).abs() < 1e-9
}

pub(super) fn corners(bars: &[Bar]) -> Vec<[usize; 3]> {
    let each = threes(bars).into_iter().map(|three| sorted(&three));
    let uneven = each.filter(|three| !paired(three));
    uneven.map(|three| three.map(|(index, _)| index)).collect()
}

pub(super) fn balls(bars: &[Bar]) -> Vec<Fill> {
    let each = threes(bars).into_iter().map(|three| sorted(&three));
    let each = each.filter(paired);
    each.map(|[(_, one), (_, two), (_, up)]| {
        if up.r - one.r < 1e-9 {
            ball(&one, &two, &up)
        } else {
            elbow(&one, &two, &up)
        }
    })
    .collect()
}
