use std::collections::{BTreeSet, HashMap, HashSet};

use super::super::{Block, Item, Layer, Mark, Sheet, Viewport};
use super::shape::{Blocks, outline, spots};
use super::{layer, spaces};
use crate::shape::{Polyline, Shape, Vertex};
use crate::{BBox, Point, Segment};

const FINE: f64 = 2000.0;
const DEEPEST: u8 = 8;
const LEAST_TURN: f64 = 0.05;
const MOST_TURN: f64 = 10.0;

#[derive(Default)]
struct Drawn {
    lines: Vec<Segment>,
    words: Vec<(String, BBox)>,
}

struct Reader<'a> {
    blocks: Blocks<'a>,
    slack: f64,
}

const fn grown(area: BBox, by: f64) -> BBox {
    BBox {
        min: Point::new(area.min.x - by, area.min.y - by),
        max: Point::new(area.max.x + by, area.max.y + by),
    }
}

fn holds(area: BBox, own: BBox) -> bool {
    own.min.x >= area.min.x
        && own.min.y >= area.min.y
        && own.max.x <= area.max.x
        && own.max.y <= area.max.y
}

impl Reader<'_> {
    fn turn(&self, radius: f64) -> f64 {
        let flat = (1.0 - self.slack / (2.0 * radius.max(self.slack))).clamp(-1.0, 1.0);
        (2.0 * flat.acos().to_degrees()).clamp(LEAST_TURN, MOST_TURN)
    }

    fn path(&self, own: &Polyline, out: &mut Drawn) {
        let widest = own.vertices.iter().zip(own.vertices.iter().cycle().skip(1));
        let radius = widest
            .filter(|(a, _)| a.bulge.abs() > f64::EPSILON)
            .map(|(a, b)| {
                let chord = a.at.distance_sq(b.at).sqrt();
                chord * a.bulge.mul_add(a.bulge, 1.0) / (4.0 * a.bulge.abs())
            })
            .fold(0.0, f64::max);
        let flat = own.flattened(self.turn(radius));
        let ends = flat
            .iter()
            .skip(1)
            .chain(own.closed.then(|| flat.first()).flatten());
        out.lines
            .extend(flat.iter().zip(ends).map(|(a, b)| Segment::new(*a, *b)));
    }

    fn round(&self, centre: Point, radius: f64, start: f64, sweep: f64, out: &mut Drawn) {
        let steps = (sweep.to_degrees() / self.turn(radius)).ceil().max(1.0);
        let at = |k: f64| {
            let (sin, cos) = (start + sweep * k / steps).sin_cos();
            Point::new(centre.x + radius * cos, centre.y + radius * sin)
        };
        let (mut k, mut from) = (0.0, at(0.0));
        while k < steps {
            k += 1.0;
            let to = at(k);
            out.lines.push(Segment::new(from, to));
            from = to;
        }
    }

    fn take(&self, mark: &Mark, depth: u8, out: &mut Drawn) {
        match (mark, outline(mark)) {
            (_, Some(Shape::Line(own))) => out.lines.push(own),
            (_, Some(Shape::Polyline(own))) => self.path(&own, out),
            (_, Some(Shape::Circle(own))) => {
                self.round(own.center, own.radius, 0.0, std::f64::consts::TAU, out);
            }
            (_, Some(Shape::Arc(own))) => {
                let sweep = (own.end - own.start).rem_euclid(std::f64::consts::TAU);
                let whole = if sweep > 0.0 {
                    sweep
                } else {
                    std::f64::consts::TAU
                };
                self.round(own.center, own.radius, own.start, whole, out);
            }
            (Mark::Dimension { block, .. }, _)
                if depth < DEEPEST && !self.blocks.items(block).is_empty() =>
            {
                for item in self.blocks.items(block) {
                    self.take(&item.mark, depth.saturating_add(1), out);
                }
            }
            (Mark::Hatch(fill), _) => {
                for ring in &fill.loops {
                    let vertices = spots(ring).map(|[x, y]| Vertex {
                        at: Point::new(x, y),
                        bulge: 0.0,
                    });
                    let own = Polyline {
                        vertices: vertices.collect(),
                        closed: true,
                    };
                    self.path(&own, out);
                }
                let look = (fill.solid, &fill.pattern, fill.angle, fill.scale);
                self.word(format!("{look:?}"), mark, out);
            }
            _ => self.word(format!("{mark:?}"), mark, out),
        }
    }

    fn word(&self, text: String, mark: &Mark, out: &mut Drawn) {
        if let Some(area) = self.blocks.area(mark) {
            out.words.push((text, area));
        }
    }

    fn of(&self, item: Option<&Item>) -> Drawn {
        let mut out = Drawn::default();
        if let Some(item) = item {
            self.take(&item.mark, 0, &mut out);
        }
        out
    }
}

fn clipped(own: Segment, area: BBox) -> Option<(f64, f64)> {
    let (dx, dy) = (own.b.x - own.a.x, own.b.y - own.a.y);
    let mut held = (0.0_f64, 1.0_f64);
    for (from, way, low, high) in [
        (own.a.x, dx, area.min.x, area.max.x),
        (own.a.y, dy, area.min.y, area.max.y),
    ] {
        if way.abs() <= f64::EPSILON {
            if from < low || from > high {
                return None;
            }
            continue;
        }
        let (a, b) = ((low - from) / way, (high - from) / way);
        held = (held.0.max(a.min(b)), held.1.min(a.max(b)));
    }
    (held.0 < held.1).then_some(held)
}

fn beyond(own: Segment, area: BBox) -> Vec<Segment> {
    let at = |t: f64| {
        Point::new(
            own.a.x + (own.b.x - own.a.x) * t,
            own.a.y + (own.b.y - own.a.y) * t,
        )
    };
    match clipped(own, area) {
        None => vec![own],
        Some((from, to)) => [(0.0, from), (to, 1.0)]
            .into_iter()
            .filter(|(a, b)| b > a)
            .map(|(a, b)| Segment::new(at(a), at(b)))
            .collect(),
    }
}

fn covered(own: Segment, by: &[Segment], near: f64) -> bool {
    let long = own.a.distance_sq(own.b).sqrt();
    if long <= near {
        return true;
    }
    let (ux, uy) = ((own.b.x - own.a.x) / long, (own.b.y - own.a.y) / long);
    let seen = |p: Point| {
        let (x, y) = (p.x - own.a.x, p.y - own.a.y);
        (x * ux + y * uy, y * ux - x * uy)
    };
    let mut spans: Vec<(f64, f64)> = by
        .iter()
        .filter_map(|other| {
            let ((a, up), (b, down)) = (seen(other.a), seen(other.b));
            let (mut low, mut high) = (a.min(b).max(0.0), a.max(b).min(long));
            if low > high + near {
                return None;
            }
            if (b - a).abs() > f64::EPSILON {
                let off = |t: f64| up + (down - up) * (t - a) / (b - a);
                let steep = (off(low).abs() > near) || (off(high).abs() > near);
                if steep {
                    return None;
                }
            } else if up.abs().min(down.abs()) > near {
                return None;
            }
            low -= near;
            high += near;
            Some((low, high))
        })
        .collect();
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut done = 0.0_f64;
    for (low, high) in spans {
        if low > done {
            return false;
        }
        done = done.max(high);
    }
    done >= long
}

fn kept(from: &Drawn, to: &Drawn, area: BBox, near: f64) -> bool {
    let words = from
        .words
        .iter()
        .filter(|(_, at)| !holds(area, *at))
        .all(|(text, _)| to.words.iter().any(|(own, _)| own == text));
    words
        && from
            .lines
            .iter()
            .flat_map(|own| beyond(*own, area))
            .all(|own| covered(own, &to.lines, near))
}

fn crosses(own: &Drawn, area: BBox) -> bool {
    own.words.iter().any(|(_, at)| !holds(area, *at))
        || own.lines.iter().any(|line| !beyond(*line, area).is_empty())
}

fn dressed_same(was: (&Sheet, &Item), now: (&Sheet, &Item)) -> bool {
    let (old, new) = (&was.1.look, &now.1.look);
    layer(was.0, was.1) == layer(now.0, now.1)
        && old.color == new.color
        && old.linetype == new.linetype
        && old.lineweight == new.lineweight
}

fn changed_blocks<'a>(was: &'a Sheet, now: &'a Sheet) -> HashSet<&'a str> {
    let old: HashMap<&str, &Block> = was.blocks.iter().map(|b| (b.name.as_str(), b)).collect();
    let same = |own: &Block| {
        old.get(own.name.as_str()).is_none_or(|old| {
            old.base == own.base
                && old.items.len() == own.items.len()
                && old
                    .items
                    .iter()
                    .zip(&own.items)
                    .all(|(a, b)| a.mark == b.mark && dressed_same((was, a), (now, b)))
        })
    };
    let mut out: HashSet<&str> = now
        .blocks
        .iter()
        .filter(|own| !same(own))
        .map(|own| own.name.as_str())
        .collect();
    for _ in 0..DEEPEST {
        let more: Vec<&str> = now
            .blocks
            .iter()
            .filter(|own| !out.contains(own.name.as_str()))
            .filter(|own| own.items.iter().any(|item| uses(item, &out)))
            .map(|own| own.name.as_str())
            .collect();
        if more.is_empty() {
            break;
        }
        out.extend(more);
    }
    out
}

fn uses(item: &Item, blocks: &HashSet<&str>) -> bool {
    matches!(&item.mark, Mark::Insert(own) if blocks.contains(own.block.as_str()))
}

fn redrawn(item: &Item, blocks: &HashSet<&str>) -> bool {
    matches!(&item.mark, Mark::Dimension { block, .. } if blocks.contains(block.as_str()))
}

fn through(area: BBox, own: &Viewport) -> Option<BBox> {
    if own.twist.abs() > f64::EPSILON || own.height <= 0.0 || own.view_height <= 0.0 {
        return None;
    }
    let [x, y] = own.centre;
    let (wide, high) = (own.width / 2.0, own.height / 2.0);
    let low = Point::new(area.min.x.max(x - wide), area.min.y.max(y - high));
    let top = Point::new(area.max.x.min(x + wide), area.max.y.min(y + high));
    if low.x >= top.x || low.y >= top.y {
        return None;
    }
    let scale = own.view_height / own.height;
    let [vx, vy] = own.view;
    let at = |p: Point| Point::new(vx + (p.x - x) * scale, vy + (p.y - y) * scale);
    Some(BBox {
        min: at(low),
        max: at(top),
    })
}

fn size(area: BBox) -> f64 {
    (area.max.x - area.min.x) * (area.max.y - area.min.y)
}

fn looks_same(old: &Layer, new: &Layer) -> bool {
    old.color == new.color
        && old.linetype.eq_ignore_ascii_case(&new.linetype)
        && old.lineweight == new.lineweight
        && old.off == new.off
}

fn numbered(items: &[Item]) -> HashMap<(&str, usize), &Item> {
    let mut seen: HashMap<&str, usize> = HashMap::new();
    let keyed = items.iter().map(|item| {
        let many = seen.entry(item.look.handle.as_str()).or_default();
        let key = (item.look.handle.as_str(), *many);
        *many = many.saturating_add(1);
        (key, item)
    });
    keyed.collect()
}

#[must_use]
pub fn strays(was: &Sheet, now: &Sheet, area: Option<BBox>) -> Vec<String> {
    let mut out: Vec<String> = was
        .layers
        .iter()
        .filter(|old| {
            now.layers
                .iter()
                .find(|new| new.name.eq_ignore_ascii_case(&old.name))
                .is_some_and(|new| !looks_same(old, new))
        })
        .map(|old| format!("layer {}", old.name))
        .collect();
    let changed = changed_blocks(was, now);
    let below = now.viewports.iter().filter_map(|own| through(area?, own));
    let below = below.max_by(|a, b| size(*a).total_cmp(&size(*b)));
    for (old, new) in spaces(was).into_iter().zip(spaces(now)) {
        let area = if new.name == "model" { below } else { area };
        let (before, after) = (numbered(old.items), numbered(new.items));
        let slack = area.map_or(f64::EPSILON, |own| {
            own.min.distance_sq(own.max).sqrt() / FINE
        });
        let (left, right) = (
            Reader {
                blocks: Blocks::of(was),
                slack,
            },
            Reader {
                blocks: Blocks::of(now),
                slack,
            },
        );
        let keys: BTreeSet<_> = before.keys().chain(after.keys()).copied().collect();
        let mut told: BTreeSet<&str> = BTreeSet::new();
        for key in keys {
            let pair = (before.get(&key).copied(), after.get(&key).copied());
            let (same, dressed) = match pair {
                (Some(a), Some(b)) => {
                    let dressed = dressed_same((was, a), (now, b)) && !uses(b, &changed);
                    (
                        dressed && a.mark == b.mark && !redrawn(b, &changed),
                        dressed,
                    )
                }
                _ => (false, true),
            };
            if same || told.contains(key.0) {
                continue;
            }
            let stray = area.is_none_or(|area| {
                let area = grown(area, slack);
                let (a, b) = (left.of(pair.0), right.of(pair.1));
                !dressed && (crosses(&a, area) || crosses(&b, area))
                    || !kept(&a, &b, area, 2.0 * slack)
                    || !kept(&b, &a, area, 2.0 * slack)
            });
            if stray {
                told.insert(key.0);
            }
        }
        out.extend(told.into_iter().map(str::to_owned));
    }
    out
}
