use std::collections::HashMap;
use std::sync::Arc;

use arc_machine::Node;
use arc_kernel::solid::{Body, V3};

pub(crate) use crate::ink::flat::{Box2, Ink, P2, Path2, Stroke, sampled};
pub(crate) use crate::ink::merge::{merge, near, path_bounds, runs_on};
pub(crate) use crate::ink::paper::Item;
use crate::layout::sheet::View;
use crate::layout::marks::Frame;
use crate::project::view::axis;
use crate::project::view::behind::Face;
pub(crate) use crate::project::view::fit::settle;
use crate::project::view::section::Loop;
pub(crate) use crate::project::view::sight::Trace;

pub(crate) fn settled(strokes: &[Stroke]) -> Vec<Stroke> {
    let (thick, other): (Vec<Stroke>, Vec<Stroke>) = strokes
        .iter()
        .cloned()
        .partition(|stroke| matches!(stroke.ink, Ink::Outline | Ink::Hidden));
    let mut strokes = merge(&thick);
    settle(&mut strokes);
    strokes.extend(other);
    crate::project::view::sight::poly::simplify(&mut strokes);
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

    pub(crate) fn own_all(views: &mut [Self], root: &Node, bodies: &[Body]) {
        let owned = crate::project::view::share::share_lpt(
            views,
            |view| view.strokes.len().saturating_mul(view.traces.len().max(1)),
            |view| view.compute_own(root, bodies),
        );
        for (view, data) in views.iter_mut().zip(owned) {
            view.apply_own(data);
        }
    }

    pub(crate) fn cuts(&self, frame: &Frame) -> Vec<Face> {
        let own = self.cut.iter().zip(&self.faced);
        let own = own.filter_map(|((_, found), name)| {
            let ring = |own: &Loop| {
                let points = sampled(own, 24).into_iter();
                points.map(|p| frame.path(&Path2::Line(p, p)).at(0.0)).collect()
            };
            Some(Face {
                owner: Arc::clone(name.as_ref()?),
                rings: found.iter().map(ring).collect(),
            })
        });
        own.collect()
    }

    pub(crate) fn hatched(
        &self,
        frame: &Frame,
        (sheet, gap): (f64, f64),
        items: &mut Vec<Item>,
    ) -> Vec<(Arc<str>, P2)> {
        let origin = frame.flat(self.planes.first().map_or(V3::default(), |(p, _)| p.at));
        let mut faces = Vec::new();
        for (index, (tone, found)) in self.cut.iter().enumerate() {
            let mut loops = found.clone();
            for p in loops.iter_mut().flatten() {
                p.0 = frame.path(&Path2::Line(p.0, p.0)).at(0.0);
            }
            for mut hatch in tone.hatches(loops, (frame.scale, sheet, gap)) {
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

    pub(crate) fn centred(&self, frame: &Frame, drawn: &[Item]) -> Vec<Trace> {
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
mod tests {
    use super::{Ink, P2, Path2, Stroke, settled};

    #[test]
    fn settled_preserves_center_and_thin_while_merging_outline_and_hidden() {
        let a = P2::new(0.0, 0.0);
        let b = P2::new(20.0, 0.0);
        let outline = Stroke {
            ink: Ink::Outline,
            path: Path2::Line(a, b),
        };
        let hidden = Stroke {
            ink: Ink::Hidden,
            path: Path2::Line(P2::new(2.0, 0.0), P2::new(18.0, 0.0)),
        };
        let center = Stroke {
            ink: Ink::Center,
            path: Path2::Line(P2::new(10.0, -5.0), P2::new(10.0, 5.0)),
        };
        let thin = Stroke {
            ink: Ink::Thin,
            path: Path2::Line(P2::new(0.0, 0.0), P2::new(10.0, 10.0)),
        };
        let out = settled(&[outline, hidden, center.clone(), thin.clone()]);
        assert_eq!(
            out.iter().filter(|s| s.ink == Ink::Outline).count(),
            1
        );
        assert_eq!(
            out.iter().filter(|s| s.ink == Ink::Hidden).count(),
            0
        );
        assert!(out.contains(&center));
        assert!(out.contains(&thin));
    }
}
