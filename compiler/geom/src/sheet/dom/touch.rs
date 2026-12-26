use std::collections::HashMap;

use super::super::{Fill, Item, Lettering, Mark, Placed, Sheet};
use super::shape::{Blocks, Kind, LEADER, TOLERANCE, outline, spots};
use crate::{BBox, Point, Segment, Shape, intersections, point_segment_distance};

const NEAR: f64 = 1e-3;
const GAP: f64 = 1.0;
const LOOSE: f64 = 0.2;
const DEFAULT_LETTER: f64 = 3.5;

struct Edge<'a> {
    item: &'a Item,
    shape: Shape,
    area: BBox,
}

pub(super) struct End<'a> {
    pub(super) at: Point,
    pub(super) on: Vec<&'a str>,
    pub(super) way: Option<Way>,
}

#[derive(Clone, Copy)]
pub(super) struct Way {
    from: Point,
    hit: Point,
}

impl Way {
    fn along(self, at: Point) -> bool {
        let (x, y) = (self.hit.x - self.from.x, self.hit.y - self.from.y);
        let off = x * (at.y - self.hit.y) - y * (at.x - self.hit.x);
        off.abs() <= NEAR * x.hypot(y)
    }

    fn meets(self, a: Point, b: Point) -> Meet {
        if self.along(a) && self.along(b) {
            Meet::Runs
        } else if [a, b].iter().any(|own| own.distance(self.hit) <= NEAR) {
            Meet::Ends
        } else {
            Meet::Apart
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Meet {
    Apart,
    Ends,
    Runs,
}

pub(super) struct Points<'a> {
    pub(super) at: Point,
    pub(super) on: Vec<&'a str>,
    pub(super) fills: Vec<&'a str>,
    pub(super) says: Vec<&'a str>,
}

pub(super) struct Touch<'a> {
    edges: Vec<Edge<'a>>,
    notes: Vec<&'a Item>,
    fills: Vec<(&'a Fill, &'a str)>,
    groups: Vec<(BBox, usize, &'a str)>,
    pub(super) blocks: Blocks<'a>,
}

const fn grown(area: BBox, by: f64) -> BBox {
    BBox {
        min: Point::new(area.min.x - by, area.min.y - by),
        max: Point::new(area.max.x + by, area.max.y + by),
    }
}

fn far(shape: &Shape, spot: Point) -> f64 {
    let pieces = shape.path().pieces;
    pieces
        .into_iter()
        .map(|piece| piece.nearest(spot).1.distance(spot))
        .fold(f64::INFINITY, f64::min)
}

fn inside(ring: &[f64], spot: Point) -> bool {
    let points: Vec<[f64; 2]> = spots(ring).collect();
    let next = points.iter().cycle().skip(1);
    let crossed = points.iter().zip(next).filter(|([ax, ay], [bx, by])| {
        (*ay > spot.y) != (*by > spot.y)
            && spot.x < (bx - ax).mul_add((spot.y - ay) / (by - ay), *ax)
    });
    crossed.count() % 2 == 1
}

fn away(from: Point, to: Point, by: f64) -> Point {
    let whole = from.distance(to);
    let step = by / whole;
    Point::new(to.x + (to.x - from.x) * step, to.y + (to.y - from.y) * step)
}

fn corners(mark: &Mark) -> Vec<Point> {
    match mark {
        Mark::Solid(points) => spots(points).map(|[x, y]| Point::new(x, y)).collect(),
        Mark::Insert(own) => vec![Point::new(own.at[0], own.at[1])],
        Mark::Point([x, y]) => vec![Point::new(*x, *y)],
        _ => Vec::new(),
    }
}

fn line(mark: &Mark) -> Option<Segment> {
    let Mark::Line([ax, ay, bx, by]) = mark else {
        return None;
    };
    Some(Segment::new(Point::new(*ax, *ay), Point::new(*bx, *by)))
}

fn pair(drawn: &[Item], value: f64) -> Option<(Point, Point)> {
    let fits = |a: Point, b: Point| (a.distance(b) - value).abs() <= NEAR;
    let heads: Vec<Vec<Point>> = drawn
        .iter()
        .map(|own| corners(&own.mark))
        .filter(|all| !all.is_empty())
        .collect();
    let tips = heads.iter().enumerate().find_map(|(index, one)| {
        let others = heads.iter().skip(index.saturating_add(1)).flatten();
        others.copied().find_map(|b| {
            let a = one.iter().copied().find(|a| fits(*a, b))?;
            Some((a, b))
        })
    });
    tips.or_else(|| {
        let mut lines = drawn.iter().filter_map(|own| line(&own.mark));
        lines
            .find(|own| fits(own.a, own.b))
            .map(|own| (own.a, own.b))
    })
}

fn foot(drawn: &[Item], tip: Point, other: Point) -> Option<(Point, Point)> {
    drawn.iter().find_map(|own| {
        let own = line(&own.mark)?;
        let on = point_segment_distance(tip, own) <= NEAR;
        let along = point_segment_distance(other, own) <= NEAR;
        let (da, db) = (own.a.distance(tip), own.b.distance(tip));
        let (close, far) = if da <= db {
            (own.a, own.b)
        } else {
            (own.b, own.a)
        };
        let level = ((other.x - tip.x) * (far.x - close.x) + (other.y - tip.y) * (far.y - close.y))
            .abs()
            > 0.9 * tip.distance(other) * close.distance(far);
        (on && !along && !level).then_some((close, far))
    })
}

fn letter(drawn: &[Item]) -> f64 {
    drawn
        .iter()
        .filter_map(|own| match &own.mark {
            Mark::Text(text) => Some(text.height),
            _ => None,
        })
        .reduce(f64::max)
        .unwrap_or(DEFAULT_LETTER)
}

impl<'a> Touch<'a> {
    pub(super) fn of(sheet: &'a Sheet, items: &'a [Item]) -> Self {
        let blocks = Blocks::of(sheet);
        let mut edges = Vec::new();
        let mut notes = Vec::new();
        let mut fills = Vec::new();
        for item in items {
            if let Some((shape, area)) = outline(&item.mark).zip(blocks.area(&item.mark)) {
                edges.push(Edge { item, shape, area });
            } else if let Mark::Hatch(own) = &item.mark {
                fills.push((own, item.look.handle.as_str()));
            } else if matches!(
                item.mark,
                Mark::Text(_)
                    | Mark::Insert(_)
                    | Mark::Dimension {
                        kind: TOLERANCE,
                        ..
                    }
            ) {
                notes.push(item);
            }
        }
        let areas: HashMap<&str, BBox> = edges
            .iter()
            .map(|edge| (edge.item.look.handle.as_str(), edge.area))
            .collect();
        let groups = sheet.bundles.iter().enumerate();
        let groups = groups.filter_map(|(index, group)| {
            let own = group.iter().filter_map(|one| areas.get(one.as_str()));
            Some((
                own.copied().reduce(BBox::union)?,
                index,
                group.first()?.as_str(),
            ))
        });
        let groups = groups.collect();
        Self {
            groups,
            edges,
            notes,
            fills,
            blocks,
        }
    }

    fn at(&self, spot: Point) -> Vec<&'a str> {
        let room = grown(
            BBox {
                min: spot,
                max: spot,
            },
            NEAR,
        );
        self.edges
            .iter()
            .filter(|edge| edge.area.intersects(room))
            .filter(|edge| far(&edge.shape, spot) <= NEAR)
            .map(|edge| edge.item.look.handle.as_str())
            .collect()
    }

    pub(super) fn meets(&self, handle: &str, way: Way) -> Meet {
        let through = |own: Point| {
            if way.along(own) {
                Meet::Runs
            } else {
                Meet::Apart
            }
        };
        let own = self.edges.iter();
        let own = own.filter(|edge| edge.item.look.handle == handle);
        own.map(|edge| match &edge.shape {
            Shape::Line(own) => way.meets(own.a, own.b),
            Shape::Polyline(own) => {
                let pairs = own.vertices.windows(2).map(|pair| match pair {
                    [a, b] => way.meets(a.at, b.at),
                    _ => Meet::Apart,
                });
                pairs.max().unwrap_or(Meet::Apart)
            }
            Shape::Circle(own) => through(own.center),
            Shape::Arc(own) => through(own.center),
        })
        .max()
        .unwrap_or(Meet::Apart)
    }

    pub(super) fn nearest(&self, handles: &[&str], spot: Point) -> Option<Point> {
        let own = |edge: &&Edge<'_>| handles.contains(&edge.item.look.handle.as_str());
        let near = self.edges.iter().filter(own).flat_map(|edge| {
            let pieces = edge.shape.path().pieces.into_iter();
            pieces.map(|piece| piece.nearest(spot).1)
        });
        near.min_by(|a, b| a.distance(spot).total_cmp(&b.distance(spot)))
    }

    fn ahead(&self, from: Point, foot: Point, reach: f64) -> (Point, Vec<&'a str>) {
        let here = self.at(foot);
        if !here.is_empty() {
            return (foot, here);
        }
        let ray = Segment::new(foot, away(from, foot, reach));
        let room = grown(BBox::of_segment(ray), NEAR);
        let shape = Shape::Line(ray);
        let mut hits: Vec<(f64, &'a str)> = Vec::new();
        for edge in self.edges.iter().filter(|edge| edge.area.intersects(room)) {
            let ends = match &edge.shape {
                Shape::Line(own) => vec![own.a, own.b],
                Shape::Polyline(own) => own.vertices.iter().map(|own| own.at).collect(),
                Shape::Circle(_) | Shape::Arc(_) => Vec::new(),
            };
            let on = ends
                .into_iter()
                .filter(|end| point_segment_distance(*end, ray) <= NEAR);
            let crossed = intersections(&shape, &edge.shape);
            let first = on
                .chain(crossed)
                .map(|hit| hit.distance(foot))
                .reduce(f64::min);
            if let Some(first) = first {
                hits.push((first, edge.item.look.handle.as_str()));
            }
        }
        let nearest = hits.iter().map(|(far, _)| *far).reduce(f64::min);
        let Some(nearest) = nearest else {
            return (foot, Vec::new());
        };
        let on = hits
            .into_iter()
            .filter(|(far, _)| *far <= nearest + NEAR)
            .map(|(_, handle)| handle)
            .collect();
        (away(from, foot, nearest), on)
    }

    pub(super) fn ends(&self, item: &Item) -> Vec<End<'a>> {
        let Mark::Dimension {
            block,
            measurement: Some(value),
            kind,
            ..
        } = &item.mark
        else {
            return Vec::new();
        };
        let drawn = self.blocks.items(block);
        match kind {
            0 | 1 => {
                let Some((a, b)) = pair(drawn, value.abs()) else {
                    return Vec::new();
                };
                let reach = GAP * letter(drawn);
                [(a, b), (b, a)]
                    .into_iter()
                    .map(|(tip, other)| match foot(drawn, tip, other) {
                        Some((from, foot)) => {
                            let (hit, on) = self.ahead(from, foot, reach);
                            let way = Some(Way { from, hit });
                            End { at: tip, on, way }
                        }
                        None => End {
                            at: tip,
                            on: self.at(tip),
                            way: None,
                        },
                    })
                    .collect()
            }
            3 | 4 => self.round(drawn, *value, *kind).into_iter().collect(),
            _ => Vec::new(),
        }
    }

    fn round(&self, drawn: &[Item], value: f64, kind: u8) -> Option<End<'a>> {
        let radius = if kind == 3 { value / 2.0 } else { value };
        let lines = drawn.iter().filter_map(|own| line(&own.mark));
        let tips = drawn
            .iter()
            .flat_map(|own| corners(&own.mark))
            .chain(lines.flat_map(|own| [own.a, own.b]));
        for tip in tips {
            let on: Vec<&str> = self
                .edges
                .iter()
                .filter(|edge| match &edge.shape {
                    Shape::Circle(own) => (own.radius - radius).abs() <= NEAR,
                    Shape::Arc(own) => (own.radius - radius).abs() <= NEAR,
                    _ => false,
                })
                .filter(|edge| far(&edge.shape, tip) <= NEAR)
                .map(|edge| edge.item.look.handle.as_str())
                .collect();
            if !on.is_empty() {
                return Some(End {
                    at: tip,
                    on,
                    way: None,
                });
            }
        }
        None
    }

    pub(super) fn points(&self, item: &Item) -> Option<Points<'a>> {
        let Mark::Dimension {
            block,
            kind: LEADER,
            text,
            ..
        } = &item.mark
        else {
            return None;
        };
        let drawn = self.blocks.items(block);
        let way: Vec<Point> = drawn.iter().find_map(|own| match &own.mark {
            Mark::Line([ax, ay, bx, by]) => Some(vec![Point::new(*ax, *ay), Point::new(*bx, *by)]),
            Mark::Poly { points, .. } => {
                Some(spots(points).map(|[x, y]| Point::new(x, y)).collect())
            }
            _ => None,
        })?;
        let (tip, tail) = (way.first().copied()?, way.last().copied()?);
        let before = way.iter().rev().nth(1).copied()?;
        let shelf = Segment::new(before, tail);
        let mut says: Vec<(f64, &'a str)> = self
            .notes
            .iter()
            .filter(|_| text.is_none())
            .filter_map(|note| Some((self.held(note, shelf)?, note.look.handle.as_str())))
            .collect();
        let nearest = says
            .iter()
            .map(|(far, _)| *far)
            .fold(f64::INFINITY, f64::min);
        says.retain(|(far, _)| *far <= nearest + NEAR);
        Some(Points {
            at: tip,
            on: self.at(tip),
            fills: self.fills(tip),
            says: says.into_iter().map(|(_, handle)| handle).collect(),
        })
    }

    fn fills(&self, tip: Point) -> Vec<&'a str> {
        self.fills
            .iter()
            .filter(|(fill, _)| {
                let rings = fill.loops.iter().filter(|ring| inside(ring, tip));
                rings.count() % 2 == 1
            })
            .map(|(_, handle)| *handle)
            .collect()
    }

    fn apart(&self, mark: &Mark, spot: Point) -> f64 {
        self.blocks.area(mark).map_or(f64::INFINITY, |area| {
            let x = spot.x.max(area.min.x).min(area.max.x);
            let y = spot.y.max(area.min.y).min(area.max.y);
            Point::new(x, y).distance(spot)
        })
    }

    pub(super) fn group(&self, spot: Point) -> Option<(usize, &'a str)> {
        let size = |area: &BBox| (area.max.x - area.min.x) * (area.max.y - area.min.y);
        self.groups
            .iter()
            .filter(|(area, ..)| area.contains(spot))
            .min_by(|(a, ..), (b, ..)| size(a).total_cmp(&size(b)))
            .map(|(_, index, name)| (*index, *name))
    }

    fn held(&self, note: &Item, shelf: Segment) -> Option<f64> {
        let (far, most) = match &note.mark {
            Mark::Text(Lettering {
                at: [x, y], height, ..
            }) => (point_segment_distance(Point::new(*x, *y), shelf), *height),
            Mark::Insert(Placed { at: [x, y], .. }) => {
                let own = point_segment_distance(Point::new(*x, *y), shelf);
                (own.min(self.apart(&note.mark, shelf.b)), NEAR)
            }
            _ => (
                self.apart(&note.mark, shelf.b),
                LOOSE * letter(self.blocks.drawing(&note.mark)),
            ),
        };
        (far <= most).then_some(far)
    }
}

pub(super) fn counted(items: &[&Item]) -> String {
    let mut by_kind: HashMap<Kind, usize> = HashMap::new();
    for item in items {
        let slot = by_kind.entry(Kind::of(&item.mark)).or_default();
        *slot = slot.saturating_add(1);
    }
    let mut all: Vec<(Kind, usize)> = by_kind.into_iter().collect();
    all.sort_unstable();
    let words = all.iter().map(|(kind, many)| kind.many(*many));
    words.collect::<Vec<_>>().join(", ")
}
