pub(crate) mod bores;
mod clip;
mod gaps;
mod bolt;
mod foot;
mod head;
mod join;
mod lean;
mod rib;
mod rings;
mod twin;

pub(crate) use crate::project::view::lines::clip::Clip;
pub(crate) use crate::project::view::lines::gaps::gaps;
pub(crate) use crate::project::view::lines::rings::Rings;

use arc_machine::Node;
use arc_kernel::solid::{Body, Box3, Curve, Leaf, Outline, Shape, V3};

use crate::project::view::lines::join::{End, Seg, merge_segs};

pub(crate) use crate::ink::flat::{Ink, P2, Path2, Stroke};
pub(crate) use crate::ink::merge::merge;
pub(crate) use crate::ink::paper::{Anchor, Item, Words};
pub(crate) use crate::ink::surface::rim;
use crate::layout::marks::Frame;
use crate::project::view::camera::Camera;
use crate::project::view::fit::settle;
use crate::project::view::sight::{Plane, project};

const FOOT: f64 = 1.0;
const SEEN_TURN: f64 = 2.0;
const RINGED: f64 = 1.2;
const NEAR: f64 = 0.05;
const COL_NEAR: f64 = 1e-3;
const MIN_OVER: f64 = 2.0;
const MAX_OVER: f64 = 3.0;
const OVER_PART: f64 = 0.15;
const MAX_RATIO: f64 = 0.35;
const TINY_OVER: f64 = 0.5;
const MIN_STUB: f64 = 4.0;
const MARK_PART: f64 = 0.35;
const MARK_MIN: f64 = 2.0;
const MARK_MAX: f64 = 3.0;
const MARK_TINY: f64 = 3.0;
const ROOM: f64 = 1.4;
const DISC: f64 = 0.25;
const SCREW: f64 = 12.0;
const WHOLE: f64 = 27.0;
const CUT_GAP: f64 = 2.0;
const BAND: f64 = 0.004;
const CUT_LONG: f64 = 6.0;
const CUT_TAIL: f64 = 8.0;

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
pub(crate) enum Center {
    Path(Path2),
    Hidden(Path2),
    Thin(P2, P2),
    Cross(P2, [f64; 4]),
    Radial(P2, P2, f64),
    Bolt(P2, P2, f64),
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
        open: [bool; 2],
        shelf: Option<(P2, P2)>,
        mode: crate::project::view::level::DrawMode,
    },
}

#[derive(Clone, Copy)]
pub(crate) enum Held {
    All,
    Behind(Plane),
    Through(Plane),
}

pub(crate) fn straight(camera: &Camera, a: V3, b: V3, r: f64) -> Center {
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

fn tapped(root: &Node, leaf: &Leaf) -> bool {
    leaf.cut && root.inherited(&leaf.path, |node| node.hint("cad", "thread").map(|_| ())).is_some()
}

fn drawn((outline, hole, tapped): (&Outline, bool, bool), (a, b): (P2, P2), strokes: &[Stroke]) -> Option<f64> {
    if a.to(b) < 1e-6 {
        let room = if hole { ROOM } else { 1.0 };
        let (small, big) = outline
            .vertices
            .iter()
            .map(|v| v.y)
            .filter(|y| *y > NEAR)
            .fold((f64::MAX, 0.0_f64), |(lo, hi), y| (lo.min(y), hi.max(y)));
        let round = |r: f64, at: P2| {
            let mut wide = outline.vertices.iter().map(|v| v.y);
            at.to(a) < NEAR
                && (wide.any(|y| r > y - NEAR && r < y * room + NEAR)
                    || (!hole && r > small - NEAR && r < big + NEAR))
        };
        let rounds = strokes.iter().filter_map(|stroke| match stroke.path {
            Path2::Arc {
                center,
                radius,
                sweep,
                ..
            } if round(radius, center) => Some((radius, sweep.abs())),
            _ => None,
        });
        let (r, turn) = rounds.fold((0.0_f64, 0.0), |(r, turn), (own, sweep)| {
            (r.max(own), turn + sweep)
        });
        return (turn > SEEN_TURN).then_some(r);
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
                && level.iter().any(|r| (s.abs() - r).abs() < NEAR || (tapped && s.abs() < *r && s.abs() > r / 2.0))
        });
    shown.then(|| outline.bounds().1.1)
}

fn ringed(at: P2, strokes: &[Stroke]) -> bool {
    let turn = strokes.iter().map(|stroke| match stroke.path {
        Path2::Arc { center, sweep, .. } if stroke.ink == Ink::Outline && center.to(at) < NEAR => sweep.abs(),
        _ => 0.0,
    });
    turn.sum::<f64>() > RINGED
}

fn foot(ground: f64, leaf: &Leaf) -> bool {
    let up = leaf.cut && leaf.pose.x.z.abs() > 1.0 - 1e-6;
    up && leaf.bounds.low.z < ground + FOOT
}

pub(crate) fn centers(
    root: &Node,
    bodies: &[Body],
    (camera, strokes): (&Camera, &[Stroke]),
    held: Held,
) -> Vec<Center> {
    centers_clipped(root, bodies, (camera, strokes), held, &Clip::empty())
}

pub(crate) fn centers_clipped(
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
    let lows = bodies.iter().filter_map(Body::bounds).map(|b| b.low.z);
    let ground = lows.fold(f64::INFINITY, f64::min);
    let kept: Vec<(&Body, Option<Vec<Stroke>>)> = bodies
        .iter()
        .enumerate()
        .filter(|(_, body)| body.bounds().is_some_and(|b| near(&b)))
        .map(|(index, body)| (body, clip.drawn_of(index, body)))
        .collect();
    out.extend(
        kept.iter()
            .filter_map(|(body, own)| lean::seen(body, camera, own.as_deref()?)),
    );
    let leaves = kept.iter().flat_map(|(body, own)| {
        let own = own.as_deref();
        body.leaves.iter().map(move |leaf| (*body, own, leaf))
    });
    for (body, own, leaf) in leaves.filter(|(_, _, leaf)| !leaf.fill) {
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
            if flat >= 1e-6 && leaf.cut && bores::cone(outline) {
                continue;
            }
            let disc = flat >= 1e-6 && flat < high.1 * DISC;
            let shown = flat < 1e-6 || ((flat - (b - a).size()).abs() < 1e-6 && !disc);
            let ends = (camera.flat(a), camera.flat(b));
            let look = (outline, leaf.cut, tapped(root, leaf));
            let seen = own.is_none_or(|own| !own.is_empty());
            let radius = drawn(look, ends, strokes)
                .filter(|_| seen && own.is_none_or(|own| drawn(look, ends, own).is_some()))
                .or_else(|| (foot(ground, leaf) && (flat > 1e-6 || ringed(ends.0, strokes))).then_some(high.1))
                .or_else(|| (seen && !leaf.cut && flat > 1e-6 && high.1 < SCREW && head::rests(ends, high.1, strokes)).then_some(high.1));
            if shown && let Some(r) = radius {
                let (a, b) = if !leaf.cut && flat > 1e-6 && high.1 < SCREW {
                    bolt::stem(body, leaf, (a, b))
                } else if foot(ground, leaf) {
                    foot::held(camera, (a, b), strokes)
                } else {
                    (a, b)
                };
                let center = straight(camera, a, b, r);
                let depth = camera.toward.dot(a).max(camera.toward.dot(b));
                let arms = match center {
                    Center::Cross(at, _) => {
                        let arms = trimmed(body, camera, (a, b), r);
                        let run = if foot(ground, leaf) { foot::reach(at, r, strokes) } else { rib::reach(at, r, strokes) };
                        Some([0, 1, 2, 3].map(|i| if arms[i] > 0.0 { arms[i].max(run[i]) } else { 0.0 }))
                    }
                    _ => None,
                };
                if !leaf.cut && flat > 1e-6 && high.1 < SCREW {
                    clip.through(center, depth, &mut out);
                } else {
                    clip.push(center, depth, arms, &mut out);
                }
            } else if leaf.cut {
                bores::push(body, leaf, camera, strokes, clip, &mut out);
            }
            continue;
        }
        if leaf.cut || !outline.edges().all(|edge| edge.round().is_some()) {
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

pub(crate) fn steps(route: &[P2], reach: &Box3, mark: char) -> Center {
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
        *first = first.along(way, -CUT_GAP - CUT_LONG);
    }
    if let Some(last) = points.last_mut() {
        *last = last.along(way, CUT_GAP + CUT_LONG);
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
        let dash = |end: bool| if end { CUT_LONG } else { 3.0_f64.min(long / 3.0) };
        items.extend([
            rule(Ink::Frame, a, a.along(a.way(b), dash(index == 0))),
            rule(Ink::Frame, b.along(b.way(a), dash(index == last)), b),
        ]);
    }
    for (end, side) in [(points.first(), -1.0), (points.last(), 1.0)] {
        let Some(end) = end else { continue };
        cut_arrow(end.along(way, -side * CUT_LONG / 2.0), P2::new(way.x * side, way.y * side), look, mark, items);
    }
}

pub(crate) fn met(strokes: &[Stroke], camera: &Camera, (at, look): (V3, V3), reach: Box3) -> Box3 {
    let run = look.cross(camera.toward);
    let way = P2::default().way(camera.flat(run));
    let spot = camera.flat(at);
    let size = reach.high - reach.low;
    let band = BAND * size.x.max(size.y).max(size.z);
    let local = |p: P2| {
        let off = P2::new(p.x - spot.x, p.y - spot.y);
        (off.dot(way), off.dot(way.left()))
    };
    let (mut low, mut high) = (f64::MAX, f64::MIN);
    for stroke in strokes.iter().filter(|stroke| stroke.ink == Ink::Outline) {
        let spots: Vec<(f64, f64)> = (0..=16)
            .map(|step| local(stroke.path.at(f64::from(step) / 16.0)))
            .collect();
        for pair in spots.windows(2) {
            let [(a, up), (b, to)] = *pair else { continue };
            if up.max(to) < -band || up.min(to) > band {
                continue;
            }
            for level in [up.clamp(-band, band), to.clamp(-band, band)] {
                let t = if (to - up).abs() < 1e-9 {
                    0.0
                } else {
                    (level - up) / (to - up)
                };
                let along = (b - a).mul_add(t, a);
                (low, high) = (low.min(along), high.max(along));
            }
            if (to - up).abs() < 1e-9 {
                (low, high) = (low.min(b), high.max(b));
            }
        }
    }
    let mut out = reach;
    if low > high {
        return out;
    }
    let (from, to) = (at + run * low, at + run * high);
    for (part, a, b, side) in [
        (run.x, &mut out.low.x, &mut out.high.x, (from.x, to.x)),
        (run.y, &mut out.low.y, &mut out.high.y, (from.y, to.y)),
        (run.z, &mut out.low.z, &mut out.high.z, (from.z, to.z)),
    ] {
        if part.abs() > 0.999 {
            (*a, *b) = (side.0.min(side.1).max(*a), side.0.max(side.1).min(*b));
        }
    }
    out
}

fn cut_arrow(tip: P2, out: P2, look: P2, mark: char, items: &mut Vec<Item>) {
    let tail = tip.along(look, -CUT_TAIL);
    items.push(Item::Stroke(Stroke {
        ink: Ink::Dim,
        path: Path2::Line(tail, tip),
    }));
    items.push(Item::Arrow { tip, from: tail });
    items.push(Item::Words(Words {
        at: tip
            .along(look, -CUT_TAIL / 2.0)
            .along(out, 4.0)
            .shift(0.0, -2.5),
        text: mark.to_string(),
        height: 5.0,
        turn: 0.0,
        anchor: Anchor::Middle,
        ink: Ink::Text,
    }));
}

impl Center {
    pub(crate) const fn trace(&self) -> bool {
        matches!(self, Self::Trace { .. })
    }

    pub(crate) const fn kept(&self) -> bool {
        matches!(
            self,
            Self::Trace { .. }
                | Self::Steps { .. }
                | Self::Look { .. }
                | Self::Level { .. }
                | Self::Ring { .. }
                | Self::Path(Path2::Arc { .. })
                | Self::Hidden(Path2::Arc { .. })
        )
    }

    pub(crate) fn among(&self, frame: &Frame, spots: &[P2]) -> bool {
        let at = match self {
            Self::Cross(at, _) | Self::Radial(at, _, _) | Self::Bolt(at, _, _) | Self::Ring { at, .. } => *at,
            Self::Thin(a, b) => a.mix(*b, 0.5),
            Self::Path(Path2::Arc { center, .. }) | Self::Hidden(Path2::Arc { center, .. }) => {
                *center
            }
            Self::Path(path) | Self::Hidden(path) => path.at(0.5),
            Self::Trace { .. } | Self::Steps { .. } | Self::Level { .. } | Self::Look { .. } => {
                return true;
            }
        };
        let at = frame.path(&Path2::Line(at, at)).at(0.0);
        spots.iter().any(|spot| spot.to(at) < 0.05)
    }
}

pub(crate) fn draw(centers: &mut dyn Iterator<Item = &Center>, frame: &Frame) -> Vec<Item> {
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
            Center::Hidden(path) => {
                if path.closed() || path.length() * frame.scale >= MIN_STUB {
                    items.push(Item::Stroke(Stroke {
                        ink: Ink::Hidden,
                        path: frame.path(path),
                    }));
                }
            }
            Center::Thin(a, b) => {
                if a.to(*b) > 1e-6 {
                    items.push(Item::Stroke(Stroke {
                        ink: Ink::Thin,
                        path: frame.path(&Path2::Line(*a, *b)),
                    }));
                }
            }
            Center::Radial(p, hub, r) => {
                let radial = if hub.to(*p) < 1e-6 {
                    P2::new(1.0, 0.0)
                } else {
                    hub.way(*p)
                };
                for way in [radial] {
                    segs.push(Seg {
                        a: p.along(way, -*r),
                        b: p.along(way, *r),
                        ends: (End::Mark, End::Mark),
                    });
                }
            }
            Center::Bolt(p, hub, r) => bolt::draw(*p, *hub, *r, frame, &mut items),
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
                crate::project::view::facing::look((*at, *way, *mark), frame, &mut items);
            }
            Center::Steps { stops, mark } => route(stops, *mark, frame, &mut items),
            Center::Level {
                from,
                to,
                mode,
                ..
            } => {
                crate::project::view::level::draw_center((*from, *to), *mode, frame, &mut items);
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
                let look = frame.flat(V3::default()).way(frame.flat(*look));
                for run in [run, -run] {
                    let end = *at + run * deep(run);
                    let p = frame.flat(end);
                    let way = frame.flat(V3::default()).way(frame.flat(run));
                    let a = p.along(way, CUT_GAP);
                    let b = a.along(way, CUT_LONG);
                    items.push(Item::Stroke(Stroke {
                        ink: Ink::Frame,
                        path: Path2::Line(a, b),
                    }));
                    cut_arrow(a.mix(b, 0.5), way, look, *mark, &mut items);
                }
            }
        }
    }
    let mut extended = Vec::new();
    for seg in merge_segs(segs) {
        let len = seg.a.to(seg.b);
        if seg.ends == (End::Flush, End::Flush)
            && frame.scale.is_finite()
            && frame.scale > 0.0
            && len * frame.scale < MIN_STUB
        {
            continue;
        }
        let over = overshoot(len, frame.scale);
        let mark_over = if frame.scale.is_finite() && frame.scale > 0.0 {
            let paper = len * frame.scale;
            let least = if paper < MARK_TINY {
                MARK_PART * paper
            } else {
                MARK_MIN
            };
            (MARK_PART * paper).clamp(least, MARK_MAX) / frame.scale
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
            ends: seg.ends,
        });
    }
    for seg in twin::single(merge_segs(extended), frame.scale) {
        let path = Path2::Line(seg.a, seg.b);
        let paper = path.length() * frame.scale;
        let brief = seg.ends == (End::Mark, End::Mark) && paper < WHOLE;
        if brief && paper >= 5.0 {
            let mid = seg.a.mix(seg.b, 0.5);
            let way = seg.a.way(seg.b);
            let half = paper * 0.5;
            let core = (0.12 * paper).clamp(0.8, 2.2);
            let gap = (0.08 * paper).clamp(0.55, 1.3);
            if core + gap < half - 0.8 {
                let s = frame.scale;
                for (lo, hi) in [
                    (-half, -(core + gap)),
                    (-core, core),
                    (core + gap, half),
                ] {
                    let piece = Path2::Line(mid.along(way, lo / s), mid.along(way, hi / s));
                    items.push(Item::Stroke(Stroke {
                        ink: Ink::Thin,
                        path: frame.path(&piece),
                    }));
                }
                continue;
            }
        }
        items.push(Item::Stroke(Stroke {
            ink: if brief { Ink::Thin } else { Ink::Center },
            path: frame.path(&path),
        }));
    }
    let mut others = merge(&others);
    settle(&mut others);
    others.retain(|stroke| {
        stroke.path.closed() || stroke.path.length() * frame.scale >= MIN_STUB
    });
    for stroke in others {
        items.push(Item::Stroke(Stroke {
            ink: Ink::Center,
            path: frame.path(&stroke.path),
        }));
    }
    items
}
