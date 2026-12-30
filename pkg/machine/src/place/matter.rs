use std::f64::consts::TAU;

use arc_kernel::solid::{Body, Box3, Leaf, Pose, Shape, V3};

use super::Placer;
use super::store::RawPiece;
use super::types::Found;
use super::way::{at, set, unit};

const FAR: f64 = 10.0;
const NEAR: f64 = 0.01;
pub(super) const SAME: f64 = 1e-6;
const EVEN: usize = 5;
const CELLS: [f64; 5] = [0.1, 0.3, 0.5, 0.7, 0.9];

#[derive(Clone, Copy, Debug)]
pub(super) struct Face {
    pub(super) axis: usize,
    pub(super) high: bool,
    pub(super) plane: Option<f64>,
}

impl Face {
    pub(super) fn out(self) -> V3 {
        let way = unit(self.axis);
        if self.high { way } else { -way }
    }

    pub(super) const fn inner(self, span: &Box3) -> V3 {
        if self.high { span.low } else { span.high }
    }

    pub(super) const fn outer(self, span: &Box3) -> V3 {
        if self.high { span.high } else { span.low }
    }
}

#[derive(Clone, Debug)]
pub(super) struct Mass {
    pub(super) body: Body,
    pub(super) span: Box3,
}

impl Placer<'_> {
    fn gather(&self, id: usize, pose: &Pose, cut: Option<bool>, out: &mut Vec<Leaf>) -> Found<()> {
        if self.entry(id)?.solid {
            if self.cuts(id)? == cut {
                for raw in self.raws(id)? {
                    let leaf = Leaf::new(String::new(), raw.shape, pose.then(&raw.pose))
                        .with_kind(raw.kind)
                        .with_edge_kinds(raw.edge_kinds);
                    let leaf = leaf.trimmed(&raw.trims);
                    out.push(if raw.hollow { leaf.hole() } else { leaf });
                }
            }
            return Ok(());
        }
        for child in &self.place(id)?.children {
            for inner in &child.poses {
                self.gather(child.id, &pose.then(inner), cut, out)?;
            }
        }
        Ok(())
    }

    pub(super) fn mass(&self, id: usize, pose: &Pose) -> Found<Option<Mass>> {
        let cut = self.cuts(id)? == Some(true);
        let mut leaves = Vec::new();
        self.gather(id, pose, Some(cut), &mut leaves)?;
        let body = Body {
            path: String::new(),
            leaves,
        };
        Ok(body.bounds().map(|span| Mass { body, span }))
    }

    pub(super) fn round(&self, id: usize) -> Found<bool> {
        let entry = self.entry(id)?;
        if entry.solid {
            if entry.of == "extrude" && self.view(id)?.is_none() {
                return Ok(self.raws(id)?.iter().any(|raw| even(&raw.shape)));
            }
            return Ok(["cylinder", "tube", "cone", "revolve"].contains(&entry.of.as_str()));
        }
        for child in &self.place(id)?.children {
            if self.cuts(child.id)? == Some(false) {
                let partly = |raw: &RawPiece| matches!(raw.shape, Shape::Turn { sweep, .. } if sweep < TAU);
                return Ok(self.round(child.id)? && !self.raws(child.id)?.iter().any(partly));
            }
        }
        Ok(false)
    }
}

fn others(axis: usize) -> [usize; 2] {
    match axis {
        0 => [1, 2],
        1 => [0, 2],
        _ => [0, 1],
    }
}

fn even(shape: &Shape) -> bool {
    let Shape::Extrude { outline, .. } = shape else {
        return false;
    };
    let edges: Vec<_> = outline.edges().collect();
    let Some(first) = edges.first() else {
        return false;
    };
    let size = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).hypot(a.1 - b.1);
    let (r, side) = (
        size(first.at(0.0), (0.0, 0.0)),
        size(first.at(0.0), first.at(1.0)),
    );
    let alike = |a: f64, b: f64| (a - b).abs() < SAME;
    edges.len() >= EVEN
        && edges.iter().all(|edge| {
            let (a, b) = (edge.at(0.0), edge.at(1.0));
            edge.round().is_none() && alike(size(a, (0.0, 0.0)), r) && alike(size(a, b), side)
        })
}

fn cells(low: V3, high: V3, axis: usize) -> Vec<V3> {
    let [u, v] = others(axis);
    let mix =
        |axis: usize, part: f64| (at(high, axis) - at(low, axis)).mul_add(part, at(low, axis));
    let rows = CELLS.iter().flat_map(|a| CELLS.map(|b| (*a, b)));
    rows.map(|(a, b)| set(set(low, u, mix(u, a)), v, mix(v, b)))
        .collect()
}

impl Mass {
    fn hit(&self, from: V3, face: Face) -> Option<f64> {
        let start = at(face.outer(&self.span), face.axis);
        let start = if face.high { start + FAR } else { start - FAR };
        let spans = self.body.spans(set(from, face.axis, start), -face.out());
        let (first, _) = spans.first()?;
        Some(if face.high {
            start - first
        } else {
            start + first
        })
    }

    pub(super) fn under(&self, p: V3, face: Face) -> Option<f64> {
        face.plane.or_else(|| self.hit(p, face))
    }

    pub(super) fn below(&self, own: &Box3, face: Face) -> Option<f64> {
        if face.plane.is_some() {
            return face.plane;
        }
        let (mut low, mut high) = (own.low, own.high);
        for axis in others(face.axis) {
            let (a, b) = (
                at(own.low, axis).max(at(self.span.low, axis)),
                at(own.high, axis).min(at(self.span.high, axis)),
            );
            if b - a < SAME {
                return None;
            }
            (low, high) = (set(low, axis, a), set(high, axis, b));
        }
        let hits = cells(low, high, face.axis).into_iter();
        let hits = hits.filter_map(|p| self.hit(p, face));
        hits.reduce(|a, b| if (a > b) == face.high { a } else { b })
    }

    pub(super) fn flat(&self, face: Face) -> bool {
        let plane = at(face.inner(&self.span), face.axis);
        let deep = if face.high {
            plane + NEAR
        } else {
            plane - NEAR
        };
        let standing = self.body.leaves.iter().filter(|leaf| {
            !leaf.cut && (at(face.inner(&leaf.bounds), face.axis) - plane).abs() < NEAR
        });
        let mut spots = standing.flat_map(|leaf| cells(leaf.bounds.low, leaf.bounds.high, face.axis));
        spots.any(|p| self.body.contains(set(p, face.axis, deep)))
    }

    fn planes(&self, face: Face) -> Vec<f64> {
        if let Some(plane) = face.plane {
            return vec![plane];
        }
        let mut out = Vec::new();
        for leaf in &self.body.leaves {
            out.push(at(face.outer(&leaf.bounds), face.axis));
            if let Shape::Extrude { outline, length } = &leaf.shape {
                let ends = [0.0, *length].into_iter();
                let spots = ends.flat_map(|x| {
                    let each = outline.vertices.iter();
                    each.map(move |vertex| V3::new(x, vertex.x, vertex.y))
                });
                out.extend(spots.map(|p| at(leaf.pose.apply(p), face.axis)));
            }
        }
        out.sort_by(f64::total_cmp);
        out.dedup_by(|a, b| (*a - *b).abs() < SAME);
        out
    }
}

pub(super) fn corners(
    (one, first): (&Mass, Face),
    (two, second): (&Mass, Face),
    through: V3,
) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    let seconds = two.planes(second);
    for a in one.planes(first) {
        for b in &seconds {
            let p = set(set(through, first.axis, a), second.axis, *b);
            let p = p + (first.out() + second.out()) * NEAR;
            let filled = |p: V3| one.body.contains(p) || two.body.contains(p);
            let wall = one.body.contains(p - first.out() * (2.0 * NEAR));
            let floor = two.body.contains(p - second.out() * (2.0 * NEAR));
            if !filled(p) && wall && floor {
                out.push((a, *b));
            }
        }
    }
    out
}
