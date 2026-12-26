use std::collections::BTreeMap;

use arc_geom::{Point, SpatialIndex};

use super::fit::{ALONG, Frame};
use super::flat::Flat;
use super::{Known, near};

const THINNEST: f64 = 0.3;
const THICKEST: f64 = 0.9;

#[derive(Clone, Copy)]
struct Bar {
    base: usize,
    at: Point,
    wide: f64,
    high: f64,
}

pub(super) struct Pair {
    pub(super) bases: [usize; 2],
    pub(super) frame: Frame,
}

struct Lines<'a> {
    all: &'a [Flat],
    index: &'a SpatialIndex,
}

impl Lines<'_> {
    fn near(&self, spot: Point) -> impl Iterator<Item = (Point, Point)> + '_ {
        let held = self.index.query_point(spot.x, spot.y, super::CLOSE);
        held.into_iter()
            .filter_map(|at| self.all.get(at).and_then(Flat::ends))
    }

    fn legs(&self, from: Point, [dx, dy]: [f64; 2]) -> Vec<[f64; 2]> {
        let own = self.near(from).filter_map(|(a, b)| {
            let far = if from.distance(a) <= super::CLOSE {
                b
            } else if from.distance(b) <= super::CLOSE {
                a
            } else {
                return None;
            };
            let way = [far.x - from.x, far.y - from.y];
            let long = way[0].hypot(way[1]);
            let square = way[0].mul_add(dx, way[1] * dy).abs() <= super::CLOSE;
            (square && long > super::CLOSE).then_some(way)
        });
        own.collect()
    }

    fn bars(&self) -> Vec<Bar> {
        let mut out: Vec<Bar> = Vec::new();
        for (base, own) in self.all.iter().enumerate() {
            let Some((a, b)) = own.ends() else {
                continue;
            };
            let wide = a.distance(b);
            if wide <= super::CLOSE {
                continue;
            }
            let along = [(b.x - a.x) / wide, (b.y - a.y) / wide];
            let far = self.legs(b, along);
            for [x, y] in self.legs(a, along) {
                if far.iter().any(|[u, v]| near(x, *u) && near(y, *v)) {
                    out.push(Bar {
                        base,
                        at: Point::new(
                            f64::midpoint(a.x, b.x) + x / 2.0,
                            f64::midpoint(a.y, b.y) + y / 2.0,
                        ),
                        wide,
                        high: x.hypot(y),
                    });
                }
            }
        }
        out
    }

    fn walled(&self, one: &Bar, two: &Bar, [_, outer, width]: [f64; 3]) -> bool {
        let gap = one.at.distance(two.at);
        let part = (outer - gap) / 2.0 / gap;
        let past = |from: Point, to: Point| {
            let x = (to.x - from.x).mul_add(part, to.x);
            let y = (to.y - from.y).mul_add(part, to.y);
            let mut walls = self.near(Point::new(x, y));
            walls.any(|(a, b)| a.distance(b) >= width * ALONG - super::CLOSE)
        };
        past(one.at, two.at) && past(two.at, one.at)
    }
}

const fn middle(row: &Known) -> f64 {
    let [inner, outer, _] = row.size;
    f64::midpoint(inner, outer)
}

fn fits(row: &Known, gap: f64, own: &Bar) -> bool {
    let [inner, outer, width] = row.size;
    let thick = (outer - inner) / 2.0;
    near(middle(row), gap)
        && (thick * THINNEST..=thick * THICKEST).contains(&own.high)
        && (width * THINNEST..=width).contains(&own.wide)
}

pub(super) fn pairs(all: &[Flat], index: &SpatialIndex, known: &[Known]) -> Vec<Pair> {
    let lines = Lines { all, index };
    let mut sizes: BTreeMap<[String; 2], Vec<Bar>> = BTreeMap::new();
    for own in lines.bars() {
        let key = [own.wide, own.high].map(|size| format!("{size:.1}"));
        let held = sizes.entry(key).or_default();
        if held
            .iter()
            .all(|kept| kept.at.distance(own.at) > super::CLOSE)
        {
            held.push(own);
        }
    }
    let mut rows: Vec<&Known> = known.iter().collect();
    rows.sort_by(|a, b| middle(a).total_cmp(&middle(b)));
    let mut out = Vec::new();
    for held in sizes.values() {
        for (at, one) in held.iter().enumerate() {
            for two in held.iter().skip(at + 1) {
                let gap = one.at.distance(two.at);
                let from = rows.partition_point(|row| middle(row) < gap - super::CLOSE);
                let close = rows.iter().skip(from);
                let mut close = close.take_while(|row| middle(row) <= gap + super::CLOSE);
                let met = close.any(|row| fits(row, gap, one) && lines.walled(one, two, row.size));
                if met {
                    out.push(Pair {
                        bases: [one.base, two.base],
                        frame: Frame::between(one.at, two.at, one.high / 2.0),
                    });
                }
            }
        }
    }
    out
}
