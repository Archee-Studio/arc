pub(crate) mod bores;
mod clip;
mod draw;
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
pub(crate) use self::draw::{clear_trace_labels, draw_styled};
pub(crate) use crate::project::view::lines::gaps::gaps;
pub(crate) use crate::project::view::lines::rings::Rings;

use arc_machine::Node;
use arc_kernel::solid::{Body, Box3, Curve, Leaf, Outline, Shape, V3};

pub(crate) use crate::ink::flat::{Ink, P2, Path2, Stroke};
pub(crate) use crate::ink::surface::rim;
use crate::layout::marks::Frame;
use crate::project::view::camera::Camera;
use crate::project::view::sight::{Plane, project};

const FOOT: f64 = 1.0;
const SEEN_TURN: f64 = 2.0;
const RINGED: f64 = 1.2;
const NEAR: f64 = 0.05;
const COL_NEAR: f64 = 1e-3;
const ROOM: f64 = 1.4;
const DISC: f64 = 0.25;
const SCREW: f64 = 12.0;
const BAND: f64 = 0.004;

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
    };
    let lows = bodies.iter().filter_map(Body::bounds).map(|b| b.low.z);
    let ground = lows.fold(f64::INFINITY, f64::min);
    let kept: Vec<(usize, &Body, Option<Vec<Stroke>>)> = bodies
        .iter()
        .enumerate()
        .filter(|(_, body)| body.bounds().is_some_and(|b| near(&b)))
        .map(|(index, body)| (index, body, clip.drawn_of(index, body)))
        .collect();
    out.extend(
        kept.iter()
            .filter_map(|(_, body, own)| lean::seen(body, bodies, camera, own.as_deref()?)),
    );
    let leaves = kept.iter().flat_map(|(index, body, own)| {
        let index = *index;
        let own = own.as_deref();
        body.leaves.iter().map(move |leaf| (index, *body, own, leaf))
    });
    for (body_idx, body, own, leaf) in leaves.filter(|(_, _, _, leaf)| !leaf.fill) {
        if clip.strict_holes()
            && leaf.cut
            && let Held::Behind(plane) = held
            && plane.clears(&leaf.bounds)
        {
            continue;
        }
        let Shape::Turn { outline, sweep } = &leaf.shape else {
            continue;
        };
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
            let blocked_hole = clip.strict_holes()
                && leaf.cut
                && clip.is_cut(body_idx)
                && matches!(held, Held::Behind(plane) if {
                    let ax = leaf.pose.x.unit();
                    ax.dot(plane.toward).abs() < 0.1
                        && plane.toward.dot(leaf.pose.at - plane.at).abs() > high.1 - NEAR
                        && clip.in_cut_mask(ends.0.mix(ends.1, 0.5))
                });
            if blocked_hole {
                continue;
            }
            let is_foot = foot(ground, leaf)
                && (!clip.strict_holes()
                    || match held {
                        Held::All => true,
                        Held::Behind(plane) => plane.holds(&leaf.bounds),
                    });
            let look = (outline, leaf.cut, tapped(root, leaf));
            let seen = own.is_none_or(|own| !own.is_empty());
            let radius = drawn(look, ends, strokes)
                .filter(|_| seen && own.is_none_or(|own| drawn(look, ends, own).is_some()))
                .or_else(|| (seen && is_foot && (flat > 1e-6 || ringed(ends.0, strokes))).then_some(high.1))
                .or_else(|| (seen && !leaf.cut && flat > 1e-6 && high.1 < SCREW && head::rests(ends, high.1, strokes)).then_some(high.1));
            if shown && let Some(r) = radius {
                let (a, b) = if !leaf.cut && flat > 1e-6 && high.1 < SCREW {
                    bolt::stem(body, leaf, (a, b))
                } else if is_foot {
                    foot::held(camera, (a, b), strokes)
                } else {
                    (a, b)
                };
                let center = straight(camera, a, b, r);
                let depth = camera.toward.dot(a).max(camera.toward.dot(b));
                let arms = match center {
                    Center::Cross(at, _) => {
                        let arms = trimmed(body, camera, (a, b), r);
                        let run = if is_foot { foot::reach(at, r, strokes) } else { rib::reach(at, r, strokes) };
                        let [a0, a1, a2, a3] = arms;
                        let [r0, r1, r2, r3] = run;
                        let pick = |a: f64, r: f64| if a > 0.0 { a.max(r) } else { 0.0 };
                        Some([pick(a0, r0), pick(a1, r1), pick(a2, r2), pick(a3, r3)])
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
