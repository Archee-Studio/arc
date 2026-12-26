use std::collections::HashMap;
use std::sync::Arc;

use arc_design::Node;
use arc_solid::{Body, V3};

use super::{View, axis, hatch};
use crate::fit::settle;
use crate::flat::{Box2, Ink, P2, Path2, Stroke};
use crate::marks::Frame;
use crate::merge::{merge, near, path_bounds, runs_on};
use crate::paper::Item;
use crate::sight::Trace;

pub(super) fn settled(strokes: &[Stroke]) -> Vec<Stroke> {
    let (thick, other): (Vec<Stroke>, Vec<Stroke>) = strokes
        .iter()
        .cloned()
        .partition(|stroke| matches!(stroke.ink, Ink::Outline | Ink::Hidden));
    let mut strokes = merge(&thick);
    settle(&mut strokes);
    strokes.extend(other);
    crate::sight::poly::simplify(&mut strokes);
    strokes
}

const SAME: f64 = 0.03;
const SPOTS: [f64; 6] = [0.07, 0.23, 0.38, 0.61, 0.79, 0.94];

struct BoundedTrace<'a> {
    name: &'a Arc<str>,
    path: &'a Path2,
    box2: Option<Box2>,
}

fn along_bounded(traces: &[BoundedTrace<'_>], stroke: &Path2) -> Option<Arc<str>> {
    let middle = stroke.at(0.5);
    let mut names: Vec<&Arc<str>> = Vec::new();
    for trace in traces {
        if !names.contains(&trace.name)
            && trace.box2.is_none_or(|b| b.holds(middle))
            && near(trace.path, middle)
        {
            names.push(trace.name);
        }
    }
    if let [] | [_] = names.as_slice() {
        return names.first().map(|name| Arc::clone(name));
    }
    let under = |name: &Arc<str>, p: P2| {
        traces
            .iter()
            .filter(|trace| trace.name == name && trace.box2.is_none_or(|b| b.holds(p)))
            .any(|trace| near(trace.path, p))
    };
    let spots = SPOTS.map(|t| stroke.at(t));
    let score = |name: &Arc<str>| spots.iter().filter(|p| under(name, **p)).count();
    let scored = names.into_iter().map(|name| (score(name), name));
    let best = scored.reduce(|best, next| if next.0 > best.0 { next } else { best });
    best.map(|(_, name)| Arc::clone(name))
}

#[cfg(test)]
fn along(traces: &[Trace], stroke: &Path2) -> Option<Arc<str>> {
    let bounded: Vec<BoundedTrace<'_>> = traces
        .iter()
        .map(|(name, path)| BoundedTrace {
            name,
            path,
            box2: path_bounds(path, SAME),
        })
        .collect();
    along_bounded(&bounded, stroke)
}

struct OwnedData {
    owners: Vec<Option<Arc<str>>>,
    axes: Vec<axis::Axis>,
    faced: Vec<Option<Arc<str>>>,
}

impl View {
    fn compute_own(&self, root: &Node, bodies: &[Body]) -> OwnedData {
        let only: Option<Arc<str>> = match bodies {
            [body] => Some(body.path.as_str().into()),
            _ => None,
        };
        let bounded: Vec<BoundedTrace<'_>> = if only.is_some() {
            Vec::new()
        } else {
            self.traces
                .iter()
                .map(|(name, path)| BoundedTrace {
                    name,
                    path,
                    box2: path_bounds(path, SAME),
                })
                .collect()
        };
        let owners = self
            .strokes
            .iter()
            .map(|stroke| {
                if !matches!(stroke.ink, Ink::Outline | Ink::Hidden | Ink::Thin) {
                    return None;
                }
                only.clone()
                    .or_else(|| along_bounded(&bounded, &stroke.path))
            })
            .collect();
        let axes = axis::axes(root, bodies, &self.camera);
        let named = |body: usize| bodies.get(body).map(|body| body.path.as_str().into());
        let faced = self.cut.iter().map(|(tone, _)| named(tone.body)).collect();
        OwnedData {
            owners,
            axes,
            faced,
        }
    }

    fn apply_own(&mut self, data: OwnedData) {
        self.traces.clear();
        self.owners = data.owners;
        self.axes = data.axes;
        self.faced = data.faced;
    }

    pub(super) fn own_all(views: &mut [Self], root: &Node, bodies: &[Body]) {
        let owned = crate::share::share_lpt(
            views,
            |view| view.strokes.len().saturating_mul(view.traces.len().max(1)),
            |view| view.compute_own(root, bodies),
        );
        for (view, data) in views.iter_mut().zip(owned) {
            view.apply_own(data);
        }
    }

    pub(super) fn hatched(
        &self,
        frame: &Frame,
        gaps: (f64, f64),
        items: &mut Vec<Item>,
    ) -> Vec<(Arc<str>, P2)> {
        let origin = frame.flat(self.planes.first().map_or(V3::default(), |(p, _)| p.at));
        let mut faces = Vec::new();
        let tones = hatch::recolor(&self.cut, frame.scale);
        for (index, (tone, (_, found))) in tones.into_iter().zip(&self.cut).enumerate() {
            let mut loops = found.clone();
            for p in loops.iter_mut().flatten() {
                p.0 = frame.path(&Path2::Line(p.0, p.0)).at(0.0);
            }
            for mut hatch in tone.hatches(loops, (frame.scale, gaps)) {
                hatch.origin = origin;
                let first = hatch.loops.first().and_then(|points| points.first());
                if let (Some(Some(name)), Some((at, _))) = (self.faced.get(index), first) {
                    faces.push((Arc::clone(name), *at));
                }
                items.push(Item::Hatch(hatch));
            }
        }
        faces
    }

    pub(super) fn centred(&self, frame: &Frame, drawn: &[Item]) -> Vec<Trace> {
        let axes: Vec<(&axis::Axis, Path2)> = self
            .axes
            .iter()
            .map(|axis| (axis, frame.path(&axis.path)))
            .collect();
        let mut shown: HashMap<&Arc<str>, usize> = HashMap::new();
        for (stroke, who) in self.strokes.iter().zip(&self.owners) {
            if let (Some(who), Ink::Outline | Ink::Thin) = (who, stroke.ink) {
                *shown.entry(who).or_default() += 1;
            }
        }
        let strokes = drawn.iter().filter_map(|item| match item {
            Item::Stroke(stroke) if stroke.ink == Ink::Center => Some(&stroke.path),
            _ => None,
        });
        strokes
            .filter_map(|stroke| {
                let through = axes.iter().any(|(_, path)| runs_on(path, stroke));
                let spot = if through {
                    None
                } else {
                    marked(&axes, frame, stroke)
                };
                let on = axes.iter().filter(|(axis, path)| match spot {
                    Some(spot) => axis.end_on(1.0).is_some() && path.at(0.0).to(spot) < SAME,
                    None => runs_on(path, stroke),
                });
                let rank = |axis: &axis::Axis| {
                    let seen = shown.get(&axis.who).copied().unwrap_or_default();
                    let (solid, size) = axis.weight();
                    (seen > 0, solid, (size / SAME).round(), seen)
                };
                let (best, _) = on.reduce(|best, next| {
                    if rank(next.0) > rank(best.0) {
                        next
                    } else {
                        best
                    }
                })?;
                Some((Arc::clone(&best.who), stroke.clone()))
            })
            .collect()
    }
}

fn marked(axes: &[(&axis::Axis, Path2)], frame: &Frame, stroke: &Path2) -> Option<P2> {
    let Path2::Line(p, q) = stroke else {
        return None;
    };
    let way = p.way(*q).left();
    let near = axes.iter().filter_map(|(axis, path)| {
        let (_, reach) = axis.end_on(frame.scale)?;
        let at = path.at(0.0);
        let off = P2::new(at.x - p.x, at.y - p.y).dot(way).abs();
        let far = at.to(*p).max(at.to(*q));
        (off < SAME && far <= reach).then_some((far, at))
    });
    near.min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, at)| at)
}

#[cfg(test)]
#[path = "own.test.rs"]
mod tests;
