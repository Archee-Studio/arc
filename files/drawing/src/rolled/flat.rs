use std::f64::consts::TAU;
use std::rc::Rc;

use arc_geom::Point;
use arc_geom::sheet::{Block, Curve, Item, Mark, Placed, Sheet};

use super::bend::{round, traced};

const DEEPEST: u8 = 8;
const STEPS: u8 = 8;

#[derive(Clone, Debug)]
pub(super) enum Shape {
    Straight,
    Round { centre: Point, radius: f64 },
    Other,
    Filled,
}

#[derive(Clone, Debug)]
pub(super) struct Flat {
    pub(super) top: usize,
    pub(super) nested: bool,
    pub(super) handle: Rc<str>,
    pub(super) shape: Shape,
    pub(super) points: Vec<Point>,
}

impl Flat {
    pub(super) const fn round(&self) -> Option<(Point, f64)> {
        match self.shape {
            Shape::Round { centre, radius } => Some((centre, radius)),
            Shape::Straight | Shape::Other | Shape::Filled => None,
        }
    }

    pub(super) const fn filled(&self) -> bool {
        matches!(self.shape, Shape::Filled)
    }

    pub(super) fn ends(&self) -> Option<(Point, Point)> {
        match (&self.shape, self.points.as_slice()) {
            (Shape::Straight, [a, b]) => Some((*a, *b)),
            _ => None,
        }
    }

    pub(super) fn area(&self) -> [f64; 4] {
        let start = [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ];
        self.points.iter().fold(start, |[x0, y0, x1, y1], p| {
            [x0.min(p.x), y0.min(p.y), x1.max(p.x), y1.max(p.y)]
        })
    }
}

type Way = Vec<(Placed, [f64; 2])>;

struct Walk<'a> {
    sheet: &'a Sheet,
    top: usize,
    handle: Rc<str>,
    out: Vec<Flat>,
}

fn sent(way: &Way, point: [f64; 2]) -> Point {
    let [x, y] = way.iter().rev().fold(point, |[x, y], (placed, base)| {
        let (sin, cos) = placed.rotation.to_radians().sin_cos();
        let [sx, sy] = placed.scale;
        let (x, y) = ((x - base[0]) * sx, (y - base[1]) * sy);
        [
            x.mul_add(cos, -(y * sin)) + placed.at[0],
            x.mul_add(sin, y * cos) + placed.at[1],
        ]
    });
    Point::new(x, y)
}

fn grown(way: &Way) -> Option<f64> {
    way.iter().try_fold(1.0, |all, (placed, _)| {
        let [x, y] = placed.scale.map(f64::abs);
        ((x - y).abs() <= x * 1e-6).then_some(all * x)
    })
}

pub(super) fn pairs(points: &[f64]) -> Vec<[f64; 2]> {
    let (own, _) = points.as_chunks::<2>();
    own.to_vec()
}

impl<'a> Walk<'a> {
    fn put(&mut self, way: &Way, shape: Shape, points: Vec<Point>) {
        if points.iter().all(|p| p.x.is_finite() && p.y.is_finite()) && !points.is_empty() {
            self.out.push(Flat {
                top: self.top,
                nested: !way.is_empty(),
                handle: Rc::clone(&self.handle),
                shape,
                points,
            });
        }
    }

    fn turn(&mut self, way: &Way, centre: [f64; 2], radius: f64, from: f64, sweep: f64) {
        let points = (0..=STEPS).map(|step| {
            let (sin, cos) = (sweep.mul_add(f64::from(step) / f64::from(STEPS), from)).sin_cos();
            sent(
                way,
                [
                    radius.mul_add(cos, centre[0]),
                    radius.mul_add(sin, centre[1]),
                ],
            )
        });
        let points = points.collect();
        let shape = match grown(way) {
            Some(by) if sweep >= TAU - 1e-6 => Shape::Round {
                centre: sent(way, centre),
                radius: radius * by,
            },
            _ => Shape::Other,
        };
        self.put(way, shape, points);
    }

    fn curve(&mut self, way: &Way, curve: &Curve) {
        let points = traced(curve).unwrap_or_else(|| pairs(&curve.control));
        let shape = match (round(&points), grown(way)) {
            (Some((centre, radius)), Some(by)) => Shape::Round {
                centre: sent(way, centre),
                radius: radius * by,
            },
            _ => Shape::Other,
        };
        let points = points.into_iter().map(|own| sent(way, own)).collect();
        self.put(way, shape, points);
    }

    fn poly(&mut self, way: &Way, points: &[[f64; 2]], bulges: &[f64], close: Option<&[f64; 2]>) {
        let next = points.iter().skip(1).chain(close);
        for (at, (a, b)) in points.iter().zip(next).enumerate() {
            let bent = bulges.get(at).is_some_and(|own| own.abs() > 1e-9);
            let shape = if bent { Shape::Other } else { Shape::Straight };
            self.put(way, shape, vec![sent(way, *a), sent(way, *b)]);
        }
    }

    fn item(&mut self, way: &mut Way, item: &Item) {
        self.handle = Rc::from(item.look.handle.as_str());
        match &item.mark {
            Mark::Line([ax, ay, bx, by]) => {
                let ends = vec![sent(way, [*ax, *ay]), sent(way, [*bx, *by])];
                self.put(way, Shape::Straight, ends);
            }
            Mark::Poly {
                points,
                bulges,
                closed,
            } => {
                let points = pairs(points);
                let close = points.first().filter(|_| *closed);
                self.poly(way, &points, bulges, close);
            }
            Mark::Circle { centre, radius } => self.turn(way, *centre, *radius, 0.0, TAU),
            Mark::Arc {
                centre,
                radius,
                angles: [from, to],
            } => {
                let sweep = (to - from).to_radians().rem_euclid(TAU);
                self.turn(way, *centre, *radius, from.to_radians(), sweep);
            }
            Mark::Hatch(fill) => {
                let points = fill.loops.iter().flat_map(|own| pairs(own));
                let points = points.map(|own| sent(way, own)).collect();
                self.put(way, Shape::Filled, points);
            }
            Mark::Spline(curve) => self.curve(way, curve),
            Mark::Insert(placed) => self.insert(way, placed),
            Mark::Ellipse { .. }
            | Mark::Text(_)
            | Mark::Dimension { .. }
            | Mark::Point(_)
            | Mark::Solid(_) => {}
        }
    }

    fn insert(&mut self, way: &mut Way, placed: &Placed) {
        let Some(block) = self.block(&placed.block) else {
            return;
        };
        if way.len() >= usize::from(DEEPEST) || placed.array.is_some() {
            return;
        }
        way.push((placed.clone(), block.base.unwrap_or_default()));
        for item in &block.items {
            self.item(way, item);
        }
        way.pop();
    }

    fn block(&self, name: &str) -> Option<&'a Block> {
        self.sheet.blocks.iter().find(|own| own.name == name)
    }
}

pub(super) fn flat(sheet: &Sheet, items: &[Item]) -> Vec<Flat> {
    let mut walk = Walk {
        sheet,
        top: 0,
        handle: Rc::from(""),
        out: Vec::new(),
    };
    for (top, item) in items.iter().enumerate() {
        walk.top = top;
        walk.item(&mut Vec::new(), item);
    }
    walk.out
}
