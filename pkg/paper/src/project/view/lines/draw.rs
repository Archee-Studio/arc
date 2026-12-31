use arc_kernel::solid::V3;

use crate::ink::flat::{Ink, P2, Path2, Stroke};
use crate::ink::merge::merge;
use crate::ink::paper::{Anchor, Item, Words};
use crate::layout::marks::Frame;
use crate::project::view::fit::settle;
use crate::project::view::lines::bolt;
use crate::project::view::lines::join::{End, Seg, merge_segs};
use crate::project::view::lines::twin;

use super::Center;

const MIN_OVER: f64 = 2.0;
const MAX_OVER: f64 = 4.5;
const OVER_PART: f64 = 0.15;
const MAX_RATIO: f64 = 0.35;
const TINY_OVER: f64 = 0.5;
const MIN_STUB: f64 = 4.0;
const MARK_PART: f64 = 0.35;
const MARK_MIN: f64 = 2.0;
const MARK_MAX: f64 = 3.0;
const MARK_TINY: f64 = 3.0;
const WHOLE: f64 = 27.0;
const CUT_GAP: f64 = 2.0;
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
        cut_arrow(
            end.along(way, -side * CUT_LONG / 2.0),
            P2::new(way.x * side, way.y * side),
            look,
            mark,
            items,
        );
    }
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

pub(crate) fn clear_trace_labels(items: &mut [Item]) {
    let obstacles: Vec<crate::ink::flat::Box2> = items
        .iter()
        .filter_map(|item| match item {
            Item::Dim(dim) => {
                let words = dim.words();
                Some(crate::layout::plan::span(&words).padded(0.6))
            }
            Item::Angle(ang) => Some(crate::layout::plan::span(&ang.words()).padded(0.6)),
            Item::Radius(rad) => Some(crate::layout::plan::span(&rad.words()).padded(0.6)),
            _ => None,
        })
        .collect();
    if obstacles.is_empty() {
        return;
    }
    for item in items.iter_mut() {
        let Item::Words(words) = item else {
            continue;
        };
        let is_trace = (words.height - 5.0).abs() < 1e-3
            && words.text.len() == 1
            && words.text.bytes().all(|b| b.is_ascii_uppercase());
        if !is_trace {
            continue;
        }
        let base = words.at;
        let hit = |at: P2| {
            let probe = Words { at, ..words.clone() };
            let box2 = crate::layout::plan::span(&probe);
            obstacles.iter().any(|ob| ob.meets(box2))
        };
        if !hit(base) {
            continue;
        }
        let offsets = [
            (0.0, -5.0),
            (0.0, 5.0),
            (-5.0, 0.0),
            (5.0, 0.0),
            (0.0, -9.0),
            (0.0, 9.0),
            (-9.0, 0.0),
            (9.0, 0.0),
        ];
        if let Some((dx, dy)) = offsets.into_iter().find(|(dx, dy)| !hit(base.shift(*dx, *dy))) {
            words.at = base.shift(dx, dy);
        }
    }
}

pub(crate) fn draw_styled(
    centers: &mut dyn Iterator<Item = &Center>,
    frame: &Frame,
    styled: bool,
) -> Vec<Item> {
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
                segs.push(Seg {
                    a: p.along(radial, -*r),
                    b: p.along(radial, *r),
                    ends: (End::Mark, End::Mark),
                });
            }
            Center::Bolt(p, hub, r) => {
                if styled {
                    segs.push(Seg {
                        a: p.shift(-*r, 0.0),
                        b: p.shift(*r, 0.0),
                        ends: (End::Mark, End::Mark),
                    });
                    segs.push(Seg {
                        a: p.shift(0.0, -*r),
                        b: p.shift(0.0, *r),
                        ends: (End::Mark, End::Mark),
                    });
                } else {
                    bolt::draw(*p, *hub, *r, frame, &mut items);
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
                crate::project::view::facing::look((*at, *way, *mark), frame, &mut items);
            }
            Center::Steps { stops, mark } => route(stops, *mark, frame, &mut items),
            Center::Level {
                from, to, mode, ..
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
                let mut inner = Vec::with_capacity(2);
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
                    inner.push(a);
                    cut_arrow(a.mix(b, 0.5), way, look, *mark, &mut items);
                }
                if styled && let [p0, p1] = inner.as_slice() {
                    items.push(Item::Stroke(Stroke {
                        ink: Ink::Center,
                        path: Path2::Line(*p0, *p1),
                    }));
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
