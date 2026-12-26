pub(super) mod bores;
mod clip;
mod gaps;
mod join;
mod rings;

pub(super) use {clip::Clip, gaps::gaps, rings::Rings};

use arc_design::Node;
use arc_solid::{Body, Box3, Curve, Leaf, Outline, Shape, V3};

use join::{End, Seg, merge_segs};

use crate::camera::Camera;
use crate::fit::settle;
use crate::flat::{Ink, P2, Path2, Stroke};
use crate::marks::Frame;
use crate::merge::merge;
use crate::paper::{Anchor, Item, Words};
use crate::sight::{Plane, project};
use crate::surface::rim;

const FOOT: f64 = 1.0;
const NEAR: f64 = 0.05;
const COL_NEAR: f64 = 1e-3;
const MIN_OVER: f64 = 1.5;
const MAX_OVER: f64 = 2.0;
const OVER_PART: f64 = 0.15;
const MAX_RATIO: f64 = 0.35;
const TINY_OVER: f64 = 0.5;
const MIN_STUB: f64 = 4.0;
const MARK_PART: f64 = 0.12;
const MARK_MIN: f64 = 0.3;
const MARK_MAX: f64 = 1.5;

fn overshoot(len: f64, scale: f64) -> f64 {
    if !(scale.is_finite() && scale > 0.0) {
        return 0.0;
    }
    let paper = len * scale;
    let cap = (OVER_PART * paper).clamp(MIN_OVER, MAX_OVER);
    let bound = (MAX_RATIO * paper).max(TINY_OVER);
    cap.min(bound) / scale
}

#[derive(Clone, Debug)]
pub(super) enum Center {
    Path(Path2),
    Cross(P2, [f64; 4]),
    Radial(P2, P2, f64),
    Trace {
        at: V3,
        look: V3,
        reach: Box3,
        mark: char,
    },
    Ring {
        at: P2,
        r: f64,
        mark: char,
    },
    Look {
        at: P2,
        way: P2,
        mark: char,
    },
    Steps {
        stops: Vec<V3>,
        mark: char,
    },
    Level {
        from: P2,
        to: P2,
        text: String,
        above: bool,
        mode: super::level::DrawMode,
        style: super::level::LevelInk,
    },
    Symbol(super::symbol::SymbolLayer),
}

#[derive(Clone, Copy)]
pub(super) enum Held {
    All,
    Behind(Plane),
    Through(Plane),
}

pub(super) fn straight(camera: &Camera, a: V3, b: V3, r: f64) -> Center {
    let (p, q) = (camera.flat(a), camera.flat(b));
    if p.to(q) < 1e-6 {
        Center::Cross(p, [r; 4])
    } else {
        Center::Path(Path2::Line(p, q))
    }
}

fn trimmed(body: &Body, camera: &Camera, ends: (V3, V3), r: f64) -> [f64; 4] {
    let Camera { right, up, .. } = *camera;
    let ways = [(right, up), (up, right), (-right, up), (-up, right)];
    let held = ways.map(|way| rim(body, ends, r, way));
    if held.contains(&true) {
        held.map(|held| if held { r } else { 0.0 })
    } else {
        [r; 4]
    }
}

fn cone(outline: &Outline) -> bool {
    outline.vertices.len() == 3
        && outline.edges().all(|edge| edge.bulge.abs() < 1e-6)
        && !outline
            .edges()
            .any(|edge| (edge.a.1 - edge.b.1).abs() < 1e-6 && edge.a.1 > NEAR)
        && outline
            .vertices
            .iter()
            .filter(|v| v.y.abs() <= NEAR)
            .count()
            >= 2
}

fn drawn(outline: &Outline, (a, b): (P2, P2), strokes: &[Stroke]) -> Option<f64> {
    if a.to(b) < 1e-6 {
        let round = |r: f64, at: P2| {
            at.to(a) < NEAR
                && outline
                    .vertices
                    .iter()
                    .any(|vertex| (vertex.y - r).abs() < NEAR)
        };
        return strokes
            .iter()
            .filter_map(|stroke| match stroke.path {
                Path2::Arc { center, radius, .. } if round(radius, center) => Some(radius),
                _ => None,
            })
            .reduce(f64::max);
    }
    let level: Vec<f64> = outline
        .edges()
        .filter(|edge| (edge.a.1 - edge.b.1).abs() < 1e-6 && edge.a.1 > NEAR)
        .map(|edge| edge.a.1)
        .collect();
    let (way, long) = (a.way(b), a.to(b));
    let off = |p: P2| P2::new(p.x - a.x, p.y - a.y);
    let shown = level.is_empty()
        || strokes.iter().any(|stroke| {
            let Path2::Line(p, q) = stroke.path else {
                return false;
            };
            let (from, to) = (off(p).dot(way), off(q).dot(way));
            let (s, t) = (off(p).dot(way.left()), off(q).dot(way.left()));
            (s - t).abs() < 1e-3
                && from.max(to).min(long) - from.min(to).max(0.0) > NEAR
                && level.iter().any(|r| (s.abs() - r).abs() < NEAR)
        });
    shown.then(|| outline.bounds().1.1)
}

fn foot(body: &Body, leaf: &Leaf) -> bool {
    let up = leaf.cut && leaf.pose.x.z.abs() > 1.0 - 1e-6;
    up && body
        .bounds()
        .is_some_and(|bounds| leaf.bounds.low.z < bounds.low.z + FOOT)
}

pub(super) fn centers(
    root: &Node,
    bodies: &[Body],
    (camera, strokes): (&Camera, &[Stroke]),
    held: Held,
) -> Vec<Center> {
    centers_clipped(root, bodies, (camera, strokes), held, &Clip::empty())
}

pub(super) fn centers_clipped(
    root: &Node,
    bodies: &[Body],
    (camera, strokes): (&Camera, &[Stroke]),
    held: Held,
    clip: &Clip,
) -> Vec<Center> {
    let mut out = Vec::new();
    let near = |b: &Box3| match held {
        Held::All => true,
        Held::Behind(plane) => !plane.clears(b),
        Held::Through(plane) => !plane.clears(b) && !plane.back().clears(b),
    };
    let thin = matches!(held, Held::Through(_));
    let kept = bodies
        .iter()
        .filter(|body| body.bounds().is_some_and(|b| near(&b)));
    let leaves = kept.flat_map(|body| body.leaves.iter().map(move |leaf| (body, leaf)));
    for (body, leaf) in leaves.filter(|(_, leaf)| !leaf.fill) {
        let Shape::Turn { outline, sweep } = &leaf.shape else {
            continue;
        };
        if thin && !near(&leaf.bounds) {
            continue;
        }
        let (low, high) = outline.bounds();
        if *sweep >= std::f64::consts::TAU {
            let a = leaf.pose.apply(V3::X * low.0);
            let b = leaf.pose.apply(V3::X * high.0);
            let flat = camera.flat(a).to(camera.flat(b));
            if flat >= 1e-6 && leaf.cut && cone(outline) {
                continue;
            }
            let shown = flat < 1e-6 || (flat - (b - a).size()).abs() < 1e-6;
            let radius = drawn(outline, (camera.flat(a), camera.flat(b)), strokes)
                .or_else(|| foot(body, leaf).then_some(high.1));
            if shown && let Some(r) = radius {
                let center = straight(camera, a, b, r);
                let depth = camera.toward.dot(a).max(camera.toward.dot(b));
                let arms =
                    matches!(center, Center::Cross(..)).then(|| trimmed(body, camera, (a, b), r));
                clip.push(center, depth, arms, &mut out);
            } else if leaf.cut {
                bores::push(body, leaf, camera, strokes, clip, &mut out);
            }
            continue;
        }
        if leaf.cut {
            continue;
        }
        let r = f64::midpoint(low.1, high.1);
        let bend = Curve::Arc {
            center: V3::default(),
            u: V3::Y * r,
            v: V3::Z * r,
            sweep: *sweep,
        };
        if let Some(path) = project(&bend.moved(&leaf.pose), camera, 0.0, 1.0) {
            let depth = leaf
                .bounds
                .corners()
                .into_iter()
                .map(|p| camera.toward.dot(p))
                .fold(f64::NEG_INFINITY, f64::max);
            clip.push(Center::Path(path), depth, None, &mut out);
        }
    }
    rings::emit_clipped(root, bodies, camera, held, Some(strokes), clip, &mut out);
    out
}

pub(super) fn traces(sections: &[f64], reach: &Box3) -> Vec<Center> {
    sections
        .iter()
        .enumerate()
        .map(|(index, x)| Center::Trace {
            at: V3::X * *x,
            look: V3::X,
            reach: *reach,
            mark: super::letter(index),
        })
        .collect()
}

pub(super) fn steps(route: &[P2], reach: &Box3, mark: char) -> Center {
    let mut stops: Vec<V3> = route
        .iter()
        .map(|p| V3::new(p.x, p.y, reach.high.z))
        .collect();
    if let Some(first) = stops.first_mut() {
        first.x = first.x.min(reach.low.x);
    }
    if let Some(last) = stops.last_mut() {
        last.x = last.x.max(reach.high.x);
    }
    Center::Steps { stops, mark }
}

fn route(stops: &[V3], mark: char, frame: &Frame, items: &mut Vec<Item>) {
    let mut points: Vec<P2> = stops.iter().map(|p| frame.flat(*p)).collect();
    let look = frame.flat(V3::default()).way(frame.flat(V3::Y));
    let way = frame.flat(V3::default()).way(frame.flat(V3::X));
    if let Some(first) = points.first_mut() {
        *first = first.along(way, -8.0);
    }
    if let Some(last) = points.last_mut() {
        *last = last.along(way, 8.0);
    }
    let rule = |ink: Ink, a: P2, b: P2| {
        Item::Stroke(Stroke {
            ink,
            path: Path2::Line(a, b),
        })
    };
    let last = points.len().saturating_sub(2);
    for (index, pair) in points.windows(2).enumerate() {
        let [a, b] = *pair else { continue };
        let long = a.to(b);
        let dash = |end: bool| if end { 6.0 } else { 3.0_f64.min(long / 3.0) };
        items.extend([
            rule(Ink::Center, a, b),
            rule(Ink::Frame, a, a.along(a.way(b), dash(index == 0))),
            rule(Ink::Frame, b.along(b.way(a), dash(index == last)), b),
        ]);
    }
    for (end, side) in [(points.first(), -1.0), (points.last(), 1.0)] {
        let Some(end) = end else { continue };
        let tip = end.along(way, -side);
        let tail = tip.along(look, -7.0);
        items.push(rule(Ink::Dim, tail, tip));
        items.push(Item::Arrow { tip, from: tail });
        items.push(Item::Words(Words {
            at: tail.along(way, side * 4.0).shift(0.0, -2.5),
            text: mark.to_string(),
            height: 5.0,
            turn: 0.0,
            anchor: Anchor::Middle,
            ink: Ink::Text,
        }));
    }
}

impl Center {
    pub(super) const fn trace(&self) -> bool {
        matches!(self, Self::Trace { .. })
    }

    pub(super) const fn kept(&self) -> bool {
        matches!(
            self,
            Self::Trace { .. }
                | Self::Steps { .. }
                | Self::Look { .. }
                | Self::Level { .. }
                | Self::Ring { .. }
                | Self::Symbol(_)
                | Self::Path(Path2::Arc { .. })
        )
    }

    pub(super) fn among(&self, frame: &Frame, spots: &[P2]) -> bool {
        let at = match self {
            Self::Cross(at, _) | Self::Radial(at, _, _) | Self::Ring { at, .. } => *at,
            Self::Path(Path2::Arc { center, .. }) => *center,
            Self::Path(path) => path.at(0.5),
            Self::Trace { .. }
            | Self::Steps { .. }
            | Self::Level { .. }
            | Self::Look { .. }
            | Self::Symbol(_) => {
                return true;
            }
        };
        let at = frame.path(&Path2::Line(at, at)).at(0.0);
        spots.iter().any(|spot| spot.to(at) < 0.05)
    }
}

pub(super) fn draw(centers: &mut dyn Iterator<Item = &Center>, frame: &Frame) -> Vec<Item> {
    let mut segs = Vec::new();
    let mut others = Vec::new();
    let mut items = Vec::new();
    for center in centers {
        match center {
            Center::Path(Path2::Line(a, b)) => segs.push(Seg {
                a: *a,
                b: *b,
                ends: (End::Extend, End::Extend),
            }),
            Center::Path(Path2::Poly(points)) if points.len() == 2 => {
                if let [a, b] = points.as_slice() {
                    segs.push(Seg {
                        a: *a,
                        b: *b,
                        ends: (End::Flush, End::Flush),
                    });
                }
            }
            Center::Path(path) => others.push(Stroke {
                ink: Ink::Outline,
                path: path.clone(),
            }),
            Center::Radial(p, hub, r) => {
                let radial = if hub.to(*p) < 1e-6 {
                    P2::new(1.0, 0.0)
                } else {
                    hub.way(*p)
                };
                for way in [radial, radial.left()] {
                    segs.push(Seg {
                        a: p.along(way, -*r),
                        b: p.along(way, *r),
                        ends: (End::Mark, End::Mark),
                    });
                }
            }
            Center::Cross(p, r) => {
                let [right, up, left, down] = *r;
                let end = |len: f64| if len > 1e-6 { End::Mark } else { End::Flush };
                let mut axis = |a: P2, b: P2, l: f64, r: f64| {
                    if l + r > 1e-6 {
                        segs.push(Seg {
                            a,
                            b,
                            ends: (end(l), end(r)),
                        });
                    }
                };
                axis(p.shift(-left, 0.0), p.shift(right, 0.0), left, right);
                axis(p.shift(0.0, -down), p.shift(0.0, up), down, up);
            }
            Center::Ring { at, r, mark } => {
                let at = frame.path(&Path2::Line(*at, *at)).at(0.0);
                let radius = r * frame.scale;
                items.push(Item::Stroke(Stroke {
                    ink: Ink::Thin,
                    path: Path2::Arc {
                        center: at,
                        radius,
                        from: 0.0,
                        sweep: std::f64::consts::TAU,
                    },
                }));
                items.push(Item::Words(Words {
                    at: at.polar(radius + 1.5, 0.8),
                    text: mark.to_string(),
                    height: 5.0,
                    turn: 0.0,
                    anchor: Anchor::Left,
                    ink: Ink::Text,
                }));
            }
            Center::Look { at, way, mark } => {
                super::facing::look((*at, *way, *mark), frame, &mut items);
            }
            Center::Steps { stops, mark } => route(stops, *mark, frame, &mut items),
            Center::Level {
                from,
                to,
                mode,
                style,
                ..
            } => {
                super::level::draw_center(*from, *to, *mode, *style, None, frame, &mut items);
            }
            Center::Symbol(layer) => {
                super::symbol::draw_layer(layer, frame, &mut items);
            }
            Center::Trace {
                at,
                look,
                reach,
                mark,
            } => {
                let run = look.cross(frame.camera.toward);
                let deep = |way: V3| {
                    let found = reach.corners().map(|p| way.dot(p - *at));
                    found.into_iter().fold(f64::MIN, f64::max)
                };
                let ends = [-deep(-*look), deep(*look)];
                let look = frame.flat(V3::default()).way(frame.flat(*look));
                let [first, second] = [run, -run].map(|run| {
                    let end = *at + run * deep(run);
                    let p = frame.flat(end);
                    let way = frame.flat(V3::default()).way(frame.flat(run));
                    let (a, b) = (p.along(way, 1.5), p.along(way, 6.0));
                    items.push(Item::Stroke(Stroke {
                        ink: Ink::Frame,
                        path: Path2::Line(a, b),
                    }));
                    let by = ends.map(|by| by * frame.scale);
                    let met = by.into_iter().find(|by| (-12.0..-5.5).contains(by));
                    let tail = b.along(look, met.map_or(-6.0, |by| by - 1.0));
                    let letter = tail.along(look, -3.0 - look.y.abs());
                    items.push(Item::Stroke(Stroke {
                        ink: Ink::Dim,
                        path: Path2::Line(tail, b),
                    }));
                    items.push(Item::Arrow { tip: b, from: tail });
                    items.push(Item::Words(Words {
                        at: letter.shift(0.0, -2.5),
                        text: mark.to_string(),
                        height: 5.0,
                        turn: 0.0,
                        anchor: Anchor::Middle,
                        ink: Ink::Text,
                    }));
                    a
                });
                items.push(Item::Stroke(Stroke {
                    ink: Ink::Center,
                    path: Path2::Line(first, second),
                }));
            }
        }
    }
    let mut extended = Vec::new();
    let merged = merge_segs(segs);
    let collinear_sibling = |index: usize, seg: &Seg| {
        let len = seg.a.to(seg.b);
        if len <= 1e-6 {
            return false;
        }
        let way = seg.a.way(seg.b);
        let perp = way.left();
        merged.iter().enumerate().any(|(other, cand)| {
            if other == index || cand.a.to(cand.b) <= len {
                return false;
            }
            let cway = cand.a.way(cand.b);
            let off_a = P2::new(cand.a.x - seg.a.x, cand.a.y - seg.a.y)
                .dot(perp)
                .abs();
            let off_b = P2::new(cand.b.x - seg.a.x, cand.b.y - seg.a.y)
                .dot(perp)
                .abs();
            way.dot(cway).abs() > 0.999 && off_a <= 0.05 && off_b <= 0.05
        })
    };
    for (index, seg) in merged.iter().enumerate() {
        let len = seg.a.to(seg.b);
        if seg.ends == (End::Flush, End::Flush)
            && frame.scale.is_finite()
            && frame.scale > 0.0
            && len * frame.scale < MIN_STUB
            && (len * frame.scale < 0.5 || collinear_sibling(index, seg))
        {
            continue;
        }
        let over = overshoot(len, frame.scale);
        let mark_over = if frame.scale.is_finite() && frame.scale > 0.0 {
            (MARK_PART * len * frame.scale).clamp(MARK_MIN, MARK_MAX) / frame.scale
        } else {
            0.0
        };
        let way = seg.a.way(seg.b);
        let tip = |p: P2, dir: f64, mode: End| match mode {
            End::Extend => p.along(way, dir * over),
            End::Mark => p.along(way, dir * mark_over),
            End::Flush => p,
        };
        extended.push(Seg {
            a: tip(seg.a, -1.0, seg.ends.0),
            b: tip(seg.b, 1.0, seg.ends.1),
            ends: (End::Flush, End::Flush),
        });
    }
    for seg in merge_segs(extended) {
        let path = Path2::Line(seg.a, seg.b);
        items.push(Item::Stroke(Stroke {
            ink: Ink::Center,
            path: frame.path(&path),
        }));
    }
    let mut others = merge(&others);
    settle(&mut others);
    for stroke in others {
        items.push(Item::Stroke(Stroke {
            ink: Ink::Center,
            path: frame.path(&stroke.path),
        }));
    }
    items
}

#[cfg(test)]
#[path = "lines.test.rs"]
mod tests;
