use std::collections::{HashMap, HashSet};

use super::super::{Block, Fill, Item, Mark, Placed, Sheet};
use super::say::{ROUGH, area, at, num, plain, put, quote, turn};
use crate::{Arc, BBox, Circle, Point, Polyline, Segment, Shape, Vertex};

pub(super) const TOLERANCE: u8 = 7;
pub(super) const LEADER: u8 = 10;
const DEEPEST: u8 = 8;
const FLAT: f64 = 1e-9;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) enum Kind {
    Line,
    Polyline,
    Circle,
    Arc,
    Ellipse,
    Spline,
    Solid,
    Point,
    Hatch,
    Dimension,
    Tolerance,
    Leader,
    Block,
    Text,
}

impl Kind {
    pub(super) const fn of(mark: &Mark) -> Self {
        match mark {
            Mark::Line(_) => Self::Line,
            Mark::Poly { .. } => Self::Polyline,
            Mark::Circle { .. } => Self::Circle,
            Mark::Arc { .. } => Self::Arc,
            Mark::Ellipse { .. } => Self::Ellipse,
            Mark::Spline(_) => Self::Spline,
            Mark::Text(_) => Self::Text,
            Mark::Dimension {
                kind: TOLERANCE, ..
            } => Self::Tolerance,
            Mark::Dimension { kind: LEADER, .. } => Self::Leader,
            Mark::Dimension { .. } => Self::Dimension,
            Mark::Hatch(_) => Self::Hatch,
            Mark::Insert(_) => Self::Block,
            Mark::Point(_) => Self::Point,
            Mark::Solid(_) => Self::Solid,
        }
    }

    pub(super) const fn word(self) -> &'static str {
        match self {
            Self::Line => "line",
            Self::Polyline => "polyline",
            Self::Circle => "circle",
            Self::Arc => "arc",
            Self::Ellipse => "ellipse",
            Self::Spline => "spline",
            Self::Text => "text",
            Self::Tolerance => "tolerance frame",
            Self::Leader => "leader",
            Self::Dimension => "dimension",
            Self::Hatch => "hatch",
            Self::Block => "block",
            Self::Point => "point",
            Self::Solid => "solid",
        }
    }

    pub(super) const fn words(self) -> &'static str {
        match self {
            Self::Hatch => "hatches",
            Self::Line => "lines",
            Self::Polyline => "polylines",
            Self::Circle => "circles",
            Self::Arc => "arcs",
            Self::Ellipse => "ellipses",
            Self::Spline => "splines",
            Self::Text => "texts",
            Self::Tolerance => "tolerance frames",
            Self::Leader => "leaders",
            Self::Dimension => "dimensions",
            Self::Block => "blocks",
            Self::Point => "points",
            Self::Solid => "solids",
        }
    }

    pub(super) fn many(self, many: usize) -> String {
        let word = if many == 1 { self.word() } else { self.words() };
        format!("{many} {word}")
    }

    pub(super) const fn drawn(self) -> bool {
        matches!(
            self,
            Self::Line
                | Self::Polyline
                | Self::Circle
                | Self::Arc
                | Self::Ellipse
                | Self::Spline
                | Self::Solid
                | Self::Point
        )
    }
}

const fn way(kind: u8) -> &'static str {
    match kind {
        0 => "linear",
        1 => "aligned",
        2 | 5 => "angle",
        3 => "diameter",
        4 | 9 => "radius",
        6 => "ordinate",
        8 => "arc length",
        _ => "size",
    }
}

pub(super) fn spots(flat: &[f64]) -> impl Iterator<Item = [f64; 2]> {
    flat.as_chunks::<2>().0.iter().copied()
}

const fn point([x, y]: [f64; 2]) -> Point {
    Point::new(x, y)
}

fn around(all: impl IntoIterator<Item = Point>) -> Option<BBox> {
    all.into_iter()
        .filter(|p| p.x.is_finite() && p.y.is_finite())
        .map(|p| BBox { min: p, max: p })
        .reduce(BBox::union)
}

pub(super) fn outline(mark: &Mark) -> Option<Shape> {
    let shape = match mark {
        Mark::Line([ax, ay, bx, by]) => {
            Shape::Line(Segment::new(Point::new(*ax, *ay), Point::new(*bx, *by)))
        }
        Mark::Poly {
            points,
            bulges,
            closed,
        } => Shape::Polyline(Polyline {
            vertices: spots(points)
                .enumerate()
                .map(|(index, own)| Vertex {
                    at: point(own),
                    bulge: bulges
                        .get(index)
                        .copied()
                        .filter(|bulge| bulge.abs() > FLAT)
                        .unwrap_or(0.0),
                })
                .collect(),
            closed: *closed,
        }),
        Mark::Circle { centre, radius } => Shape::Circle(Circle {
            center: point(*centre),
            radius: *radius,
        }),
        Mark::Arc {
            centre,
            radius,
            angles: [start, end],
        } => Shape::Arc(Arc {
            center: point(*centre),
            radius: *radius,
            start: start.to_radians(),
            end: end.to_radians(),
        }),
        _ => return None,
    };
    shape.validate().is_ok().then_some(shape)
}

pub(super) fn drawings(sheet: &Sheet) -> HashSet<&str> {
    sheet
        .entities()
        .filter_map(|item| match &item.mark {
            Mark::Dimension { block, .. } => Some(block.as_str()),
            _ => None,
        })
        .collect()
}

pub(super) struct Blocks<'a> {
    by_name: HashMap<&'a str, &'a Block>,
}

impl<'a> Blocks<'a> {
    pub(super) fn of(sheet: &'a Sheet) -> Self {
        let named = sheet.blocks.iter().map(|own| (own.name.as_str(), own));
        Self {
            by_name: named.collect(),
        }
    }

    pub(super) fn get(&self, name: &str) -> Option<&'a Block> {
        self.by_name.get(name).copied()
    }

    pub(super) fn items(&self, name: &str) -> &'a [Item] {
        self.get(name).map_or(&[], |own| own.items.as_slice())
    }

    pub(super) fn table(&self, mark: &Mark) -> &'a [Item] {
        match mark {
            Mark::Insert(own) if own.block.to_uppercase().starts_with("*T") => {
                self.items(&own.block)
            }
            _ => &[],
        }
    }

    pub(super) fn drawing(&self, mark: &Mark) -> &'a [Item] {
        match mark {
            Mark::Dimension { block, .. } => self.items(block),
            _ => &[],
        }
    }

    pub(super) fn area(&self, mark: &Mark) -> Option<BBox> {
        self.deep(mark, 0)
    }

    fn inside(&self, name: &str, depth: u8) -> Option<BBox> {
        if depth >= DEEPEST {
            return None;
        }
        self.items(name)
            .iter()
            .filter_map(|item| self.deep(&item.mark, depth.saturating_add(1)))
            .reduce(BBox::union)
    }

    fn deep(&self, mark: &Mark, depth: u8) -> Option<BBox> {
        match mark {
            Mark::Line([ax, ay, bx, by]) => around([Point::new(*ax, *ay), Point::new(*bx, *by)]),
            Mark::Poly { points, .. } => match outline(mark) {
                Some(shape) => {
                    let pieces = shape.path().pieces;
                    pieces.into_iter().map(BBox::of_piece).reduce(BBox::union)
                }
                None => around(spots(points).map(point)),
            },
            Mark::Circle {
                centre: [x, y],
                radius,
            } => around([
                Point::new(x - radius, y - radius),
                Point::new(x + radius, y + radius),
            ]),
            Mark::Arc { centre, .. } => match outline(mark) {
                Some(Shape::Arc(arc)) => Some(BBox::of_arc(arc)),
                _ => around([point(*centre)]),
            },
            Mark::Ellipse {
                centre: [x, y],
                major: [mx, my],
                ratio,
                ..
            } => {
                let (wide, high) = (mx.hypot(my * ratio), my.hypot(mx * ratio));
                around([
                    Point::new(x - wide, y - high),
                    Point::new(x + wide, y + high),
                ])
            }
            Mark::Spline(curve) => {
                around(spots(&curve.control).chain(spots(&curve.fit)).map(point))
            }
            Mark::Text(own) => around([point(own.at)]),
            Mark::Dimension { block, .. } => self.inside(block, depth),
            Mark::Hatch(fill) => around(fill.loops.iter().flat_map(|ring| spots(ring)).map(point)),
            Mark::Insert(placed) => self.placed(placed, depth),
            Mark::Point(own) => around([point(*own)]),
            Mark::Solid(points) => around(spots(points).map(point)),
        }
    }

    fn placed(&self, placed: &Placed, depth: u8) -> Option<BBox> {
        let own = around([point(placed.at)]);
        let Some(inner) = self.inside(&placed.block, depth) else {
            return own;
        };
        let [bx, by] = self
            .get(&placed.block)
            .and_then(|block| block.base)
            .unwrap_or_default();
        let [rows, columns, up, along] = placed.array.unwrap_or([1.0, 1.0, 0.0, 0.0]);
        let (sin, cos) = placed.rotation.to_radians().sin_cos();
        let [sx, sy] = placed.scale;
        let [x, y] = placed.at;
        let corners = [
            (inner.min.x, inner.min.y),
            (inner.max.x, inner.min.y),
            (inner.min.x, inner.max.y),
            (inner.max.x, inner.max.y),
        ];
        let steps = [
            (0.0, 0.0),
            ((columns - 1.0).max(0.0) * along, 0.0),
            (0.0, (rows - 1.0).max(0.0) * up),
            ((columns - 1.0).max(0.0) * along, (rows - 1.0).max(0.0) * up),
        ];
        around(steps.into_iter().flat_map(|(dx, dy)| {
            corners.map(|(cx, cy)| {
                let (px, py) = ((cx - bx) * sx + dx, (cy - by) * sy + dy);
                Point::new(x + cos * px - sin * py, y + sin * px + cos * py)
            })
        }))
    }
}

fn path(points: &[f64], bulges: &[f64], places: usize, most: usize) -> String {
    let mut out: Vec<String> = spots(points)
        .enumerate()
        .take(most)
        .map(|(index, own)| match bulges.get(index) {
            Some(bulge) if bulge.abs() > 1e-9 => {
                format!("{} bulge {}", at(own, places), num(*bulge, places))
            }
            _ => at(own, places),
        })
        .collect();
    let left = (points.len() / 2).saturating_sub(most);
    if left > 0 {
        out.push(format!("(+{left} points)"));
    }
    out.join(" > ")
}

fn hatch(fill: &Fill, places: usize, most: usize) -> String {
    let mut out = match (&fill.pattern, fill.solid) {
        (_, true) => "solid fill".to_owned(),
        (Some(name), false) => quote(name, most),
        (None, false) => "pattern".to_owned(),
    };
    if !fill.solid {
        put(
            &mut out,
            format_args!(
                " angle {} scale {}",
                num(fill.angle, ROUGH),
                num(fill.scale, ROUGH)
            ),
        );
    }
    let rings = fill.loops.len();
    if rings != 1 {
        put(&mut out, format_args!(", {rings} loops"));
    }
    let edge = around(fill.loops.iter().flat_map(|ring| spots(ring)).map(point));
    if let Some(edge) = edge {
        put(&mut out, format_args!(", {}", area(edge, places)));
    }
    out
}

fn placed(own: &Placed, places: usize, most: usize) -> String {
    let mut out = at(own.at, places);
    if turn(own.rotation) != 0.0 {
        put(
            &mut out,
            format_args!(" turned {}", num(turn(own.rotation), ROUGH)),
        );
    }
    let [sx, sy] = own.scale;
    if (sx - 1.0).abs() > 1e-9 || (sy - 1.0).abs() > 1e-9 {
        let across = if (sx - sy).abs() <= 1e-9 {
            num(sx, ROUGH)
        } else {
            at(own.scale, ROUGH)
        };
        put(&mut out, format_args!(" scale {across}"));
    }
    if let Some([rows, columns, ..]) = own.array {
        put(
            &mut out,
            format_args!(" array {} by {}", num(rows, 0), num(columns, 0)),
        );
    }
    for own in &own.attribs {
        put(
            &mut out,
            format_args!(" {}={}", quote(&own.tag, most), quote(&own.text, most)),
        );
    }
    out
}

fn sized(value: Option<f64>, kind: u8, text: Option<&str>, places: usize, most: usize) -> String {
    let mut out = way(kind).to_owned();
    if let Some(value) = value {
        put(&mut out, format_args!(" {}", num(value, places)));
    }
    let Some(text) = text else {
        return out;
    };
    let written = quote(&plain(text, value), most);
    if value.is_some() && !text.contains("<>") {
        put(&mut out, format_args!(" but written as {written}"));
    } else {
        put(&mut out, format_args!(" {written}"));
    }
    out
}

fn wide(points: &[f64], bulges: &[f64], places: usize) -> String {
    if bulges.iter().any(|own| *own != 0.0) {
        return String::new();
    }
    let ends = |side: usize| {
        let own = points.iter().skip(side).step_by(2);
        own.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), at| {
            (low.min(*at), high.max(*at))
        })
    };
    let ((x0, x1), (y0, y1)) = (ends(0), ends(1));
    if x1 < x0 {
        return String::new();
    }
    format!(", {}x{}", num(x1 - x0, places), num(y1 - y0, places))
}

pub(super) fn told(mark: &Mark, places: usize, most: usize) -> String {
    match mark {
        Mark::Line([ax, ay, bx, by]) => {
            format!("{} > {}", at([*ax, *ay], places), at([*bx, *by], places))
        }
        Mark::Poly {
            points,
            bulges,
            closed,
        } => {
            let ending = if *closed {
                format!(" closed{}", wide(points, bulges, places))
            } else {
                String::new()
            };
            format!("{}{ending}", path(points, bulges, places, most))
        }
        Mark::Circle { centre, radius } => {
            format!("{} r{}", at(*centre, places), num(*radius, places))
        }
        Mark::Arc {
            centre,
            radius,
            angles: [start, end],
        } => format!(
            "{} r{} from {} to {} deg",
            at(*centre, places),
            num(*radius, places),
            num(turn(*start), places),
            num(turn(*end), places)
        ),
        Mark::Ellipse {
            centre,
            major,
            ratio,
            params,
        } => {
            let mut out = format!(
                "{} major {} ratio {}",
                at(*centre, places),
                at(*major, places),
                num(*ratio, places)
            );
            if let Some([start, end]) = params {
                put(
                    &mut out,
                    format_args!(" from {} to {} rad", num(*start, places), num(*end, places)),
                );
            }
            out
        }
        Mark::Spline(curve) => {
            let (what, points) = if curve.control.is_empty() {
                ("through", &curve.fit)
            } else {
                ("control", &curve.control)
            };
            let ending = if curve.closed { " closed" } else { "" };
            format!(
                "degree {} {what} {}{ending}",
                curve.degree,
                path(points, &[], places, most)
            )
        }
        Mark::Text(own) => {
            let mut out = format!("{} {}", at(own.at, places), quote(&own.text, most));
            put(&mut out, format_args!(" height {}", num(own.height, ROUGH)));
            if turn(own.rotation) != 0.0 {
                put(
                    &mut out,
                    format_args!(" turned {}", num(turn(own.rotation), ROUGH)),
                );
            }
            out
        }
        Mark::Dimension {
            kind: TOLERANCE,
            text,
            ..
        } => quote(text.as_deref().unwrap_or_default(), most),
        Mark::Dimension {
            kind: LEADER, text, ..
        } => text
            .as_deref()
            .map_or_else(String::new, |text| quote(text, most)),
        Mark::Dimension {
            measurement,
            kind,
            text,
            ..
        } => sized(*measurement, *kind, text.as_deref(), places, most),
        Mark::Hatch(fill) => hatch(fill, places, most),
        Mark::Insert(own) => placed(own, places, most),
        Mark::Point(own) => at(*own, places),
        Mark::Solid(points) => path(points, &[], places, most),
    }
}

#[cfg(test)]
#[path = "shape.test.rs"]
mod tests;
