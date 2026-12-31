use std::cell::RefCell;

use acadrust::objects::{
    AssocDimensionAssociation, AssocDimensionReference, AssociativeData, AssociativeObject,
    Dictionary, ObjectType,
};
use acadrust::{CadDocument, EntityType, Handle};

pub(crate) use crate::ink::flat::{Box2, P2, Path2};
use crate::layout::check::clash::map::BoxGrid;

const ON: f64 = 1e-6;
const TRACE: f64 = 0.02;

const START: u8 = 13;
const END: u8 = 1;
const CENTER: u8 = 3;
const QUADRANT: u8 = 5;
const NEAREST: u8 = 10;

#[derive(Default)]
struct Layer {
    items: Vec<(Handle, Path2)>,
    boxes: Vec<Box2>,
    grid: RefCell<Option<BoxGrid>>,
}

impl Layer {
    fn push(&mut self, handle: Handle, path: Path2) {
        self.boxes.push(path_box(&path));
        self.items.push((handle, path));
        *self.grid.borrow_mut() = None;
    }

    fn with_grid<R>(&self, f: impl FnOnce(&BoxGrid) -> R) -> R {
        let mut slot = self.grid.borrow_mut();
        if slot.is_none() {
            *slot = Some(BoxGrid::build(self.boxes.clone()));
        }
        match slot.as_ref() {
            Some(grid) => f(grid),
            None => f(&BoxGrid::default()),
        }
    }

    fn first_in(&self, area: Box2, mut pred: impl FnMut(&Path2) -> bool) -> Option<(usize, Handle)> {
        let mut best: Option<(usize, Handle)> = None;
        self.with_grid(|grid| {
            grid.query(area, |idx| {
                if best.is_some_and(|(b, _)| idx >= b) {
                    return false;
                }
                if let Some((handle, path)) = self.items.get(idx)
                    && pred(path)
                {
                    best = Some((idx, *handle));
                }
                false
            });
        });
        best
    }

    fn hit_in(&self, area: Box2, from: P2, to: P2) -> Option<(f64, Handle)> {
        let mut best: Option<(f64, Handle)> = None;
        self.with_grid(|grid| {
            grid.query(area, |idx| {
                if let Some((handle, path)) = self.items.get(idx)
                    && let Some(t) = meet(path, from, to)
                    && best.is_none_or(|(bt, _)| t < bt)
                {
                    best = Some((t, *handle));
                }
                false
            });
        });
        best
    }
}

#[derive(Default)]
pub(crate) struct Grid {
    made: Layer,
    axes: Layer,
    thin: Layer,
}

const ROOM: f64 = 0.1;

fn path_box(path: &Path2) -> Box2 {
    let empty = Box2 {
        low: P2::default(),
        high: P2::default(),
    };
    match path {
        Path2::Line(a, b) => Box2::segment(*a, *b),
        Path2::Arc { center, radius, .. } => Box2 {
            low: center.shift(-*radius, -*radius),
            high: center.shift(*radius, *radius),
        },
        Path2::Poly(points) => Box2::around(points.iter().copied()).unwrap_or(empty),
        Path2::Bend(_) | Path2::Ellipse { .. } => {
            Box2::around((0..=128).map(|step| path.at(f64::from(step) / 128.0))).unwrap_or(empty)
        }
    }
}

fn point_box(p: P2, pad: f64) -> Box2 {
    Box2 {
        low: p.shift(-pad, -pad),
        high: p.shift(pad, pad),
    }
}

struct Grip {
    handle: Handle,
    snap: u8,
    along: f64,
}

fn gap(path: &Path2, p: P2) -> f64 {
    match path {
        Path2::Line(a, b) => {
            let size = a.to(*b).max(1e-12);
            let along = P2::new(p.x - a.x, p.y - a.y).dot(a.way(*b)) / size;
            a.mix(*b, along.clamp(0.0, 1.0)).to(p)
        }
        Path2::Arc {
            center,
            radius,
            from,
            sweep,
        } => {
            let start = if *sweep < 0.0 { from + sweep } else { *from };
            let angle = (p.y - center.y).atan2(p.x - center.x);
            let past = (angle - start + 1e-9).rem_euclid(std::f64::consts::TAU);
            if past <= sweep.abs() + 2e-9 {
                (center.to(p) - radius).abs()
            } else {
                path.at(0.0).to(p).min(path.at(1.0).to(p))
            }
        }
        Path2::Poly(points) => {
            let pairs = points.iter().zip(points.iter().skip(1));
            let near = pairs
                .map(|(a, b)| gap(&Path2::Line(*a, *b), p))
                .fold(f64::MAX, f64::min);
            if near < TRACE { 0.0 } else { near }
        }
        _ => {
            let place = |step: u32| path.at(f64::from(step) / 128.0);
            let near = (0..128)
                .map(|step| gap(&Path2::Line(place(step), place(step + 1)), p))
                .fold(f64::MAX, f64::min);
            if near < TRACE { 0.0 } else { near }
        }
    }
}

fn upright(center: P2, p: P2) -> bool {
    (p.x - center.x).abs() < ON || (p.y - center.y).abs() < ON
}

fn crossing(from: P2, to: P2, one: P2, two: P2) -> Option<f64> {
    let r = P2::new(to.x - from.x, to.y - from.y);
    let s = P2::new(two.x - one.x, two.y - one.y);
    let denom = r.x.mul_add(s.y, -(r.y * s.x));
    if denom.abs() < 1e-12 {
        return None;
    }
    let q = P2::new(one.x - from.x, one.y - from.y);
    let t = q.x.mul_add(s.y, -(q.y * s.x)) / denom;
    let u = q.x.mul_add(r.y, -(q.y * r.x)) / denom;
    ((0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u)).then_some(t)
}

fn meet(path: &Path2, from: P2, to: P2) -> Option<f64> {
    let least = |found: Option<f64>, t: Option<f64>| match (found, t) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    };
    match path {
        Path2::Line(one, two) => crossing(from, to, *one, *two),
        Path2::Poly(points) => points
            .windows(2)
            .filter_map(|pair| match pair {
                [one, two] => crossing(from, to, *one, *two),
                _ => None,
            })
            .reduce(f64::min),
        _ => {
            let mut found = None;
            let mut prev = path.at(0.0);
            for step in 1..=128 {
                let next = path.at(f64::from(step) / 128.0);
                found = least(found, crossing(from, to, prev, next));
                prev = next;
            }
            found
        }
    }
}

fn grip_point(handle: Handle, path: &Path2, p: P2) -> Option<Grip> {
    let full = path.closed();
    let snap = match path {
        _ if !full && path.at(0.0).to(p) < ON => START,
        _ if !full && path.at(1.0).to(p) < ON => END,
        Path2::Arc { center, .. } if center.to(p) < ON => CENTER,
        Path2::Arc { center, .. } if upright(*center, p) && gap(path, p) < ON => QUADRANT,
        _ => return None,
    };
    let along = match path {
        Path2::Arc { center, .. } if snap == QUADRANT => {
            let angle = (p.y - center.y).atan2(p.x - center.x);
            angle.rem_euclid(std::f64::consts::TAU)
        }
        _ => 0.0,
    };
    Some(Grip {
        handle,
        snap,
        along,
    })
}

fn grip_edge(handle: Handle, path: &Path2, p: P2) -> Option<Grip> {
    match path {
        Path2::Line(a, b) if gap(path, p) < ON => {
            let len = a.to(*b);
            let along = if len > 1e-12 { a.to(p) / len } else { 0.0 };
            Some(Grip {
                handle,
                snap: NEAREST,
                along,
            })
        }
        _ => None,
    }
}

impl Grid {
    pub(crate) fn add(&mut self, handle: Handle, path: Path2) {
        self.made.push(handle, path);
    }

    pub(crate) fn axis(&mut self, handle: Handle, path: Path2) {
        self.axes.push(handle, path);
    }

    pub(crate) fn thin(&mut self, handle: Handle, path: Path2) {
        self.thin.push(handle, path);
    }

    pub(crate) fn under(&self, p: P2) -> Option<Handle> {
        let tol = 10.0 * ON;
        self.made
            .first_in(point_box(p, tol + ROOM), |path| gap(path, p) < tol)
            .or_else(|| {
                self.thin
                    .first_in(point_box(p, ROOM), |path| gap(path, p) < ROOM)
            })
            .map(|(_, handle)| handle)
    }

    fn hit(&self, from: P2, to: P2) -> Option<Handle> {
        let area = Box2::segment(from, to).padded(TRACE);
        [&self.made, &self.axes, &self.thin]
            .into_iter()
            .filter_map(|layer| layer.hit_in(area, from, to))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, handle)| handle)
    }

    fn grip(&self, p: P2) -> Option<Grip> {
        let area = point_box(p, ON);
        let mut best_pt: Option<(usize, Grip)> = None;
        self.made.with_grid(|grid| {
            grid.query(area, |idx| {
                if best_pt.as_ref().is_some_and(|(b, _)| idx >= *b) {
                    return false;
                }
                if let Some((handle, path)) = self.made.items.get(idx)
                    && let Some(g) = grip_point(*handle, path, p)
                {
                    best_pt = Some((idx, g));
                }
                false
            });
        });
        if let Some((_, g)) = best_pt {
            return Some(g);
        }
        let first_edge = |layer: &Layer| {
            let mut best: Option<(usize, Grip)> = None;
            layer.with_grid(|grid| {
                grid.query(area, |idx| {
                    if best.as_ref().is_some_and(|(b, _)| idx >= *b) {
                        return false;
                    }
                    if let Some((handle, path)) = layer.items.get(idx)
                        && let Some(g) = grip_edge(*handle, path, p)
                    {
                        best = Some((idx, g));
                    }
                    false
                });
            });
            best.map(|(_, g)| g)
        };
        first_edge(&self.made).or_else(|| first_edge(&self.axes))
    }
}

pub(crate) fn react(doc: &mut CadDocument, handle: Handle, to: Handle) {
    if let Some(entity) = doc.get_entity_mut(handle) {
        let list = &mut entity.common_mut().reactors;
        if !list.contains(&to) {
            list.push(to);
        }
    }
}

fn point(grip: &Grip) -> AssocDimensionReference {
    AssocDimensionReference {
        class_name: "AcDbOsnapPointRef".to_owned(),
        osnap_type: grip.snap,
        xrefs: vec![grip.handle],
        osnap_distance: grip.along,
        ..AssocDimensionReference::default()
    }
}

pub(crate) fn bind(doc: &mut CadDocument, grid: &Grid, dimension: Handle, ends: (P2, P2)) {
    let tie = |p: P2, to: P2| {
        grid.grip(p).or_else(|| {
            grid.hit(p, to).map(|handle| Grip {
                handle,
                snap: NEAREST,
                along: 0.0,
            })
        })
    };
    let grips = (tie(ends.0, ends.1), tie(ends.1, ends.0));
    let mut link = AssocDimensionAssociation {
        dimension,
        ..AssocDimensionAssociation::default()
    };
    let mut held = Vec::new();
    let [first, second, ..] = &mut link.references;
    for (bit, grip, slot) in [(1, &grips.0, first), (2, &grips.1, second)] {
        if let Some(grip) = grip {
            link.associativity |= bit;
            slot.push(point(grip));
            held.push(grip.handle);
        }
    }
    if held.is_empty() {
        return;
    }
    let (list, object) = (doc.allocate_handle(), doc.allocate_handle());
    let mut names = Dictionary::new();
    names.handle = list;
    names.owner = dimension;
    names.hard_owner = true;
    names.add_entry("ACAD_DIMASSOC", object);
    let mut made = AssociativeObject::new("DIMASSOC", "AcDbDimAssoc");
    made.handle = object;
    made.owner = list;
    made.reactors = vec![list];
    made.data = AssociativeData::DimensionAssociation(link);
    doc.objects.insert(list, ObjectType::Dictionary(names));
    doc.objects.insert(object, ObjectType::Associative(made));
    if let Some(EntityType::Dimension(dim)) = doc.get_entity_mut(dimension) {
        let common = &mut dim.base_mut().common;
        common.xdictionary_handle = Some(list);
        common.reactors.push(object);
    }
    for handle in held {
        react(doc, handle, object);
    }
}
