pub(crate) use super::grid::BoxGrid;

use crate::clash::Plate;
use crate::flat::{Box2, Ink, P2, Path2};
use crate::paper::Item;

const CURVE_STEPS: u32 = 16;
const EPS: f64 = 1e-9;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Kind {
    Dim,
    Sign,
    Roughness,
    Balloon,
    Frame,
    View,
}

#[derive(Clone, Copy, Debug)]
struct Entry {
    kind: Kind,
    bounds: Box2,
}

#[derive(Clone, Copy, Debug)]
struct Seg {
    kind: Kind,
    a: P2,
    b: P2,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct ObstacleMap {
    boxes: Vec<Entry>,
    segs: Vec<Seg>,
    box_grid: BoxGrid,
    seg_grid: BoxGrid,
    built: bool,
}

#[cfg(test)]
fn turn(a: P2, b: P2, c: P2) -> f64 {
    (b.x - a.x).mul_add(c.y - a.y, -((b.y - a.y) * (c.x - a.x)))
}

#[cfg(test)]
fn on_seg(a: P2, b: P2, p: P2) -> bool {
    p.x >= a.x.min(b.x) - EPS
        && p.x <= a.x.max(b.x) + EPS
        && p.y >= a.y.min(b.y) - EPS
        && p.y <= a.y.max(b.y) + EPS
}

#[cfg(test)]
fn segs_cross(a: P2, b: P2, c: P2, d: P2) -> bool {
    let t1 = turn(a, b, c);
    let t2 = turn(a, b, d);
    let t3 = turn(c, d, a);
    let t4 = turn(c, d, b);
    if t1 * t2 < 0.0 && t3 * t4 < 0.0 {
        return true;
    }
    (t1.abs() < EPS && on_seg(a, b, c))
        || (t2.abs() < EPS && on_seg(a, b, d))
        || (t3.abs() < EPS && on_seg(c, d, a))
        || (t4.abs() < EPS && on_seg(c, d, b))
}

pub(crate) fn seg_hits_box(a: P2, b: P2, area: Box2) -> bool {
    if !(a.x.is_finite()
        && a.y.is_finite()
        && b.x.is_finite()
        && b.y.is_finite()
        && area.low.x.is_finite()
        && area.low.y.is_finite()
        && area.high.x.is_finite()
        && area.high.y.is_finite())
    {
        return false;
    }
    if a.x.max(b.x) < area.low.x
        || a.x.min(b.x) > area.high.x
        || a.y.max(b.y) < area.low.y
        || a.y.min(b.y) > area.high.y
    {
        return false;
    }
    let mut lo = 0.0_f64;
    let mut hi = 1.0_f64;
    for (from, by, low, high) in [
        (a.x, b.x - a.x, area.low.x, area.high.x),
        (a.y, b.y - a.y, area.low.y, area.high.y),
    ] {
        if by.abs() < EPS {
            if from < low || from > high {
                return false;
            }
            continue;
        }
        let (s, t) = ((low - from) / by, (high - from) / by);
        lo = lo.max(s.min(t));
        hi = hi.min(s.max(t));
    }
    lo <= hi
}

fn sign_kind(name: &str) -> Kind {
    match name {
        "ARC_PART" => Kind::Balloon,
        "ARC_FINISH" => Kind::Roughness,
        "ARC_FRAME" => Kind::Frame,
        _ => Kind::Sign,
    }
}

impl ObstacleMap {
    pub(crate) fn from_items<'a>(items: impl IntoIterator<Item = &'a Item>) -> Self {
        let mut map = Self::default();
        for item in items {
            map.add_item_as(item, None);
        }
        map.finish();
        map
    }

    fn add_box(&mut self, kind: Kind, bounds: Box2) {
        self.boxes.push(Entry { kind, bounds });
        self.built = false;
    }

    fn add_seg(&mut self, kind: Kind, a: P2, b: P2) {
        self.segs.push(Seg { kind, a, b });
        self.built = false;
    }

    fn add_path(&mut self, kind: Kind, path: &Path2) {
        let steps: u32 = if matches!(path, Path2::Line(..)) {
            1
        } else {
            CURVE_STEPS
        };
        let mut prev = path.at(0.0);
        for step in 1..=steps {
            let next = path.at(f64::from(step) / f64::from(steps));
            self.add_seg(kind, prev, next);
            prev = next;
        }
    }

    fn add_item_as(&mut self, item: &Item, owner: Option<Kind>) {
        match item {
            Item::Stroke(stroke) => {
                let kind = owner.unwrap_or(match stroke.ink {
                    Ink::Frame => Kind::Frame,
                    Ink::Dim | Ink::Text => Kind::Dim,
                    Ink::Outline
                    | Ink::Hidden
                    | Ink::Center
                    | Ink::Hatch
                    | Ink::Thin
                    | Ink::Cut
                    | Ink::Phantom => Kind::View,
                });
                self.add_path(kind, &stroke.path);
            }
            Item::Words(words) => {
                let kind = owner.unwrap_or(Kind::Sign);
                for part in words.split() {
                    self.add_box(kind, Plate::new(&part).bounds());
                }
            }
            Item::Dim(dim) => {
                let kind = owner.unwrap_or(Kind::Dim);
                for (a, b) in dim.lines() {
                    self.add_seg(kind, a, b);
                }
                for part in dim.words().split() {
                    self.add_box(kind, Plate::new(&part).bounds());
                }
            }
            Item::Lead(lead) => {
                let kind = owner.unwrap_or(Kind::Sign);
                for pair in lead.points.windows(2) {
                    if let [a, b] = *pair {
                        self.add_seg(kind, a, b);
                    }
                }
            }
            Item::Arrow { tip, from } => {
                self.add_seg(owner.unwrap_or(Kind::Sign), *tip, *from);
            }
            Item::Fill(points) => {
                let kind = owner.unwrap_or(Kind::View);
                for (a, b) in points.iter().zip(points.iter().cycle().skip(1)) {
                    self.add_seg(kind, *a, *b);
                }
                if let Some(bounds) = Box2::around(points.iter().copied())
                    && matches!(kind, Kind::Roughness | Kind::Frame | Kind::Balloon)
                {
                    self.add_box(kind, bounds);
                }
            }
            Item::Sign(sign) => {
                let kind = sign_kind(sign.name);
                let placed = sign.placed();
                let (start_b, start_s) = (self.boxes.len(), self.segs.len());
                for part in &placed {
                    self.add_item_as(part, Some(kind));
                }
                if matches!(kind, Kind::Frame | Kind::Roughness | Kind::Balloon) {
                    let mut corners = Vec::new();
                    if let Some(slice) = self.boxes.get(start_b..) {
                        for e in slice {
                            corners.extend([e.bounds.low, e.bounds.high]);
                        }
                    }
                    if let Some(slice) = self.segs.get(start_s..) {
                        for s in slice {
                            corners.extend([s.a, s.b]);
                        }
                    }
                    if let Some(bounds) = Box2::around(corners) {
                        self.add_box(kind, bounds);
                    }
                }
            }
            Item::Angle(angle) => {
                let kind = owner.unwrap_or(Kind::Dim);
                for part in angle.parts() {
                    self.add_item_as(&part, Some(kind));
                }
            }
            Item::Radius(radius) => {
                let kind = owner.unwrap_or(Kind::Dim);
                for part in radius.parts() {
                    self.add_item_as(&part, Some(kind));
                }
            }
            Item::Hatch(_) | Item::Shade { .. } => {}
        }
    }

    fn finish(&mut self) {
        if self.built {
            return;
        }
        let box_bounds = self.boxes.iter().map(|entry| entry.bounds).collect();
        self.box_grid = BoxGrid::build(box_bounds);
        let seg_boxes = self
            .segs
            .iter()
            .map(|seg| Box2::segment(seg.a, seg.b))
            .collect();
        self.seg_grid = BoxGrid::build(seg_boxes);
        self.built = true;
    }

    pub(crate) fn boxes_in(&self, area: Box2, mut visit: impl FnMut(Kind, Box2) -> bool) -> bool {
        debug_assert!(self.built);
        self.box_grid.query(area, |idx| {
            self.boxes
                .get(idx)
                .is_some_and(|entry| visit(entry.kind, entry.bounds))
        })
    }

    #[cfg(test)]
    pub(crate) fn segs_in(
        &self,
        area: Box2,
        mut visit: impl FnMut(Kind, (P2, P2)) -> bool,
    ) -> bool {
        debug_assert!(self.built);
        self.seg_grid.query(area, |idx| {
            self.segs
                .get(idx)
                .is_some_and(|seg| visit(seg.kind, (seg.a, seg.b)))
        })
    }

    #[cfg(test)]
    pub(crate) fn hits_box(&self, area: Box2, pad: f64) -> Option<Kind> {
        self.hits_box_kind(area, pad, |_| true)
    }

    #[cfg(test)]
    pub(crate) fn hits_box_kind(
        &self,
        area: Box2,
        pad: f64,
        accept: impl Fn(Kind) -> bool,
    ) -> Option<Kind> {
        let padded = area.padded(pad);
        let mut found = None;
        self.boxes_in(padded, |kind, _| {
            if accept(kind) {
                found = Some(kind);
                return true;
            }
            false
        });
        if found.is_some() {
            return found;
        }
        self.segs_in(padded, |kind, (a, b)| {
            if accept(kind) && seg_hits_box(a, b, padded) {
                found = Some(kind);
                return true;
            }
            false
        });
        found
    }

    #[cfg(test)]
    pub(crate) fn hits_seg(&self, a: P2, b: P2, pad: f64) -> Option<Kind> {
        self.hits_seg_kind(a, b, pad, |_| true)
    }

    #[cfg(test)]
    pub(crate) fn hits_seg_kind(
        &self,
        a: P2,
        b: P2,
        pad: f64,
        accept: impl Fn(Kind) -> bool,
    ) -> Option<Kind> {
        let query = Box2::spanned(a, b).padded(pad);
        let mut found = None;
        self.boxes_in(query, |kind, bounds| {
            if accept(kind) && seg_hits_box(a, b, bounds.padded(pad)) {
                found = Some(kind);
                return true;
            }
            false
        });
        if found.is_some() {
            return found;
        }
        self.segs_in(query, |kind, (c, d)| {
            if accept(kind) && segs_cross(a, b, c, d) {
                found = Some(kind);
                return true;
            }
            false
        });
        found
    }

    pub(crate) fn segs(&self) -> impl Iterator<Item = (Kind, (P2, P2))> + '_ {
        self.segs.iter().map(|seg| (seg.kind, (seg.a, seg.b)))
    }

    #[cfg(test)]
    pub(crate) const fn is_empty(&self) -> bool {
        self.boxes.is_empty() && self.segs.is_empty()
    }

    #[cfg(test)]
    pub(crate) const fn len(&self) -> usize {
        self.boxes.len() + self.segs.len()
    }
}

#[cfg(test)]
#[path = "map.test.rs"]
mod tests;
