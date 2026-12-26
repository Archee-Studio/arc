use acadrust::objects::{
    AssocDimensionAssociation, AssocDimensionReference, AssociativeData, AssociativeObject,
    Dictionary, ObjectType,
};
use acadrust::{CadDocument, EntityType, Handle};

use crate::flat::{Box2, P2, Path2};

const STEPS: u8 = 8;
const ON: f64 = 1e-6;
const TRACE: f64 = 0.02;

const START: u8 = 13;
const END: u8 = 1;
const CENTER: u8 = 3;
const QUADRANT: u8 = 5;
const NEAREST: u8 = 10;

#[derive(Default)]
pub(super) struct Grid {
    made: Vec<(Handle, Path2)>,
    rooms: Vec<Option<Box2>>,
    axes: Vec<(Handle, Path2)>,
    thin: Vec<(Handle, Path2)>,
}

const ROOM: f64 = 0.1;

fn room(path: &Path2) -> Option<Box2> {
    matches!(
        path,
        Path2::Bend(_) | Path2::Poly(_) | Path2::Ellipse { .. }
    )
    .then(|| Box2::around((0..=128).map(|step| path.at(f64::from(step) / 128.0))))
    .flatten()
}

fn inside(room: Option<&Box2>, p: P2) -> bool {
    room.is_none_or(|room| {
        room.low.x - ROOM < p.x
            && p.x < room.high.x + ROOM
            && room.low.y - ROOM < p.y
            && p.y < room.high.y + ROOM
    })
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

impl Grid {
    pub(super) fn add(&mut self, handle: Handle, path: Path2) {
        self.rooms.push(room(&path));
        self.made.push((handle, path));
    }

    pub(super) fn axis(&mut self, handle: Handle, path: Path2) {
        self.axes.push((handle, path));
    }

    pub(super) fn thin(&mut self, handle: Handle, path: Path2) {
        self.thin.push((handle, path));
    }

    pub(super) fn under(&self, p: P2) -> Option<Handle> {
        let mut made = self.made.iter().zip(&self.rooms);
        let solid =
            made.find(|((_, path), room)| inside(room.as_ref(), p) && gap(path, p) < 10.0 * ON);
        let mut thin = self.thin.iter();
        solid
            .map(|(line, _)| line)
            .or_else(|| thin.find(|(_, path)| gap(path, p) < ROOM))
            .map(|(handle, _)| *handle)
    }

    fn hit(&self, from: P2, to: P2) -> Option<Handle> {
        [&self.made, &self.axes, &self.thin]
            .into_iter()
            .flatten()
            .filter_map(|(handle, path)| meet(path, from, to).map(|t| (t, *handle)))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, handle)| handle)
    }

    pub(super) fn beside(&self, piece: &Path2) -> Option<Vec<Handle>> {
        let near = |path: &Path2, share: f64| gap(path, piece.at(share)) < 10.0 * ON;
        let whole = self
            .made
            .iter()
            .zip(&self.rooms)
            .filter(|(_, room)| inside(room.as_ref(), piece.at(0.5)))
            .find(|((_, path), _)| [0.01, 0.5, 0.99].iter().all(|share| near(path, *share)));
        if let Some(((handle, _), _)) = whole {
            return Some(vec![*handle]);
        }
        let shares = (0..STEPS).map(|step| (f64::from(step) + 0.5) / f64::from(STEPS));
        shares.map(|share| self.under(piece.at(share))).collect()
    }

    fn grip(&self, p: P2) -> Option<Grip> {
        let point = |(handle, path): &(Handle, Path2)| {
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
                handle: *handle,
                snap,
                along,
            })
        };
        let edge = |(handle, path): &(Handle, Path2)| match path {
            Path2::Line(a, b) if gap(path, p) < ON => {
                let len = a.to(*b);
                let along = if len > 1e-12 { a.to(p) / len } else { 0.0 };
                Some(Grip {
                    handle: *handle,
                    snap: NEAREST,
                    along,
                })
            }
            _ => None,
        };
        self.made
            .iter()
            .find_map(point)
            .or_else(|| self.made.iter().chain(&self.axes).find_map(edge))
    }
}

pub(super) fn react(doc: &mut CadDocument, handle: Handle, to: Handle) {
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

pub(super) fn bind(doc: &mut CadDocument, grid: &Grid, dimension: Handle, ends: (P2, P2)) {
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

#[cfg(test)]
#[path = "tie.test.rs"]
mod tests;
