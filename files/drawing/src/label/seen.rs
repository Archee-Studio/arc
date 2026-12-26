use std::collections::BTreeMap;

use acadrust::entities::{Insert, MultiLeader};
use acadrust::{CadDocument, EntityType, Handle, Vector3};
use arc_cad::P2;

use super::{Balloon, Hold, Wire, counted, spaces, used};
use crate::ink::plain;
use crate::review::more::{Hand, broad};
use crate::ring::Area;

const LEVEL: f64 = 0.02;

#[derive(Clone, Copy)]
pub(super) struct Pose {
    at: P2,
    size: f64,
}

impl Pose {
    const STILL: Self = Self {
        at: P2 { x: 0.0, y: 0.0 },
        size: 1.0,
    };

    fn of(doc: &CadDocument, own: &Insert) -> Option<Self> {
        let size = own.x_scale();
        let even = (own.y_scale() - size).abs() < 1e-6 * size.abs() && size > 0.0;
        let base = doc.block_records.get(&own.block_name)?;
        let base = match doc.get_entity(base.block_entity_handle) {
            Some(EntityType::Block(own)) => own.base_point,
            _ => Vector3::ZERO,
        };
        let at = own.insert_point;
        (even && own.rotation.abs() < 1e-6 && own.normal.z > 0.0).then(|| Self {
            at: P2::new(base.x.mul_add(-size, at.x), base.y.mul_add(-size, at.y)),
            size,
        })
    }

    fn put(self, p: Vector3) -> P2 {
        P2::new(
            p.x.mul_add(self.size, self.at.x),
            p.y.mul_add(self.size, self.at.y),
        )
    }
}

struct Ring {
    handle: Handle,
    at: P2,
    r: f64,
}

#[derive(Default)]
struct Parts {
    rings: Vec<Ring>,
    wires: Vec<Wire>,
    leaders: Vec<Wire>,
}

impl Parts {
    fn add(&mut self, entity: &EntityType, pose: Pose, within: Option<Handle>) {
        if entity.common().invisible {
            return;
        }
        let handle = entity.common().handle;
        let wire = |spots: Vec<P2>| Wire {
            handle,
            within,
            spots,
            hook: false,
        };
        match entity {
            EntityType::Circle(own) => self.rings.push(Ring {
                handle,
                at: pose.put(own.center),
                r: own.radius * pose.size,
            }),
            EntityType::Line(own) => self
                .wires
                .push(wire(vec![pose.put(own.start), pose.put(own.end)])),
            EntityType::LwPolyline(own) if !own.is_closed => {
                let straight = own.vertices.iter().all(|one| one.bulge == 0.0);
                if straight && (2..5).contains(&own.vertices.len()) {
                    let spots = own.vertices.iter();
                    let spots = spots.map(|one| Vector3::new(one.location.x, one.location.y, 0.0));
                    self.wires
                        .push(wire(spots.map(|at| pose.put(at)).collect()));
                }
            }
            EntityType::Leader(own) if own.vertices.len() > 1 => {
                let spots = own.vertices.iter().map(|at| pose.put(*at)).collect();
                self.leaders.push(wire(spots));
            }
            _ => {}
        }
    }
}

fn level(a: P2, b: P2) -> bool {
    (a.y - b.y).abs() <= LEVEL * (a.x - b.x).abs()
}

struct Mark {
    number: usize,
    middle: P2,
    wide: f64,
    height: f64,
    hold: Hold,
    body: Vec<Handle>,
}

fn under(mark: &Mark, a: P2, b: P2) -> Option<(P2, f64)> {
    let (low, high) = (a.x.min(b.x), a.x.max(b.x));
    let long = high - low;
    let drop = mark.middle.y - mark.height / 2.0 - a.y;
    let fits = level(a, b)
        && long < 6.0 * mark.height
        && long > 0.4 * mark.height
        && (-0.2 * mark.height..1.2 * mark.height).contains(&drop)
        && (low..high).contains(&mark.middle.x);
    fits.then(|| (P2::new(f64::midpoint(low, high), a.y), long / 2.0))
}

fn pointed(mut mark: Mark, parts: &Parts, owner: Handle) -> Option<Balloon> {
    let h = mark.height;
    let round = parts
        .rings
        .iter()
        .find(|ring| ring.at.to(mark.middle) < 0.8 * h && (0.7 * h..2.5 * h).contains(&ring.r));
    let mut hooked: Vec<Wire> = Vec::new();
    let (mut shelf, mut rest) = (None, None);
    if round.is_none() {
        for wire in parts.leaders.iter().chain(&parts.wires) {
            let [.., a, b] = wire.spots.as_slice() else {
                continue;
            };
            let Some(found) = under(&mark, *a, *b) else {
                continue;
            };
            if wire.spots.len() > 2 {
                hooked.push(Wire {
                    hook: true,
                    ..wire.clone()
                });
            } else if shelf.is_none() {
                rest = Some(wire.handle);
                if wire.within.is_none() {
                    mark.body.push(wire.handle);
                }
            }
            shelf = shelf.or(Some(found));
        }
    }
    let framed = round.is_some() || shelf.is_some();
    let (at, half) = match (round, shelf) {
        (Some(ring), _) => {
            if !mark.body.contains(&ring.handle) {
                mark.body.push(ring.handle);
            }
            (ring.at, ring.r)
        }
        (None, Some(found)) => found,
        (None, None) => (mark.middle.shift(0.0, -0.7 * h), mark.wide / 2.0 + 0.3 * h),
    };
    let touches = |p: P2| match (round, framed) {
        (Some(ring), _) => (p.to(ring.at) - ring.r).abs() < 0.2 * h || p.to(ring.at) < 0.3 * h,
        (None, true) => {
            let off = P2::new((p.x - at.x).abs() - half, p.y - at.y);
            off.x.abs().min(half) < 0.25 * h && off.y.abs() < 0.25 * h
        }
        (None, false) => {
            let off = P2::new((p.x - mark.middle.x).abs(), (p.y - mark.middle.y).abs());
            off.x < mark.wide / 2.0 + h && off.y < 1.2 * h
        }
    };
    let mut wires = hooked;
    let loose = parts.wires.iter().filter(|_| framed);
    for wire in parts.leaders.iter().chain(loose) {
        let known = wires.iter().any(|own| own.handle == wire.handle);
        if known || rest == Some(wire.handle) {
            continue;
        }
        let (Some(first), Some(last)) = (wire.spots.first(), wire.spots.last()) else {
            continue;
        };
        if first.to(*last) < 0.5 * h {
            continue;
        }
        if touches(*last) {
            wires.push(wire.clone());
        } else if touches(*first) && !parts.leaders.iter().any(|own| own.handle == wire.handle) {
            let mut back = wire.clone();
            back.spots.reverse();
            wires.push(back);
        }
    }
    let tips: Vec<P2> = wires
        .iter()
        .filter_map(|wire| wire.spots.first().copied())
        .collect();
    (!tips.is_empty()).then_some(Balloon {
        number: mark.number,
        at,
        half,
        height: h,
        round: round.is_some(),
        tips,
        hold: mark.hold,
        body: mark.body,
        wires,
        owner,
    })
}

fn nearby(all: &Parts, middle: P2, reach: f64) -> Parts {
    let close = |p: &P2| (p.x - middle.x).abs() < reach && (p.y - middle.y).abs() < reach;
    let wires = |own: &[Wire]| {
        let near = |wire: &&Wire| wire.spots.iter().any(close);
        own.iter().filter(near).cloned().collect()
    };
    Parts {
        rings: all
            .rings
            .iter()
            .filter(|ring| close(&ring.at))
            .map(|ring| Ring { ..*ring })
            .collect(),
        wires: wires(&all.wires),
        leaders: wires(&all.leaders),
    }
}

fn middle(area: Area) -> P2 {
    area.middle()
}

fn insert(doc: &CadDocument, own: &Insert, all: &Parts, copies: usize) -> Option<Balloon> {
    let pose = Pose::of(doc, own)?;
    let filled = own.attributes.iter().enumerate();
    let filled: Vec<_> = filled
        .filter(|(_, held)| !plain(&held.value).trim().is_empty())
        .collect();
    let mut inner = Parts::default();
    let mut words = Vec::new();
    for entity in doc.entities_in_block(&own.block_name) {
        inner.add(entity, pose, Some(own.common.handle));
        match entity {
            EntityType::Text(held) => words.push((Hand::STILL.text(held), held.common.handle)),
            EntityType::MText(held) => words.push((Hand::STILL.lines(held), held.common.handle)),
            _ => {}
        }
    }
    let mut mark = match (filled.as_slice(), words.as_slice()) {
        ([(at, held)], _) => {
            let number = counted(&plain(&held.value))?;
            let wide = broad(&held.value, held.height);
            let line = Vector3::new(held.insertion_point.x, held.insertion_point.y, 0.0);
            Mark {
                number,
                middle: P2::new(line.x + wide / 2.0, line.y + held.height / 2.0),
                wide,
                height: held.height,
                hold: Hold::Field(own.common.handle, *at),
                body: vec![own.common.handle],
            }
        }
        ([], [(plate, handle)]) if copies == 1 => {
            let number = counted(&plate.text)?;
            let place = middle(plate.area);
            Mark {
                number,
                middle: pose.put(Vector3::new(place.x, place.y, 0.0)),
                wide: plate.area.wide() * pose.size,
                height: plate.height * pose.size,
                hold: Hold::Text(*handle),
                body: vec![own.common.handle],
            }
        }
        _ => return None,
    };
    let rings = inner.rings.iter();
    let ring = rings
        .filter(|ring| ring.r > 0.6 * mark.height)
        .min_by(|a, b| a.at.to(mark.middle).total_cmp(&b.at.to(mark.middle)));
    if let Some(ring) = ring.filter(|ring| ring.at.to(mark.middle) < 1.5 * ring.r) {
        mark.middle = ring.at;
    }
    let outer = nearby(all, mark.middle, 4.0 * mark.height);
    let whole = Parts {
        rings: inner.rings,
        wires: inner.wires.into_iter().chain(outer.wires).collect(),
        leaders: inner.leaders.into_iter().chain(outer.leaders).collect(),
    };
    let insert = own.common.handle;
    let mut found = pointed(mark, &whole, own.common.owner_handle)?;
    found.body = vec![insert];
    let inside = found.wires.iter().any(|wire| wire.within.is_some());
    (copies == 1 || !inside).then_some(found)
}

fn callout(own: &MultiLeader) -> Option<Balloon> {
    let held = &own.context;
    let field = own.block_attributes.iter();
    let mut field = field.filter(|held| !held.text.trim().is_empty());
    let first = field.next();
    let (text, block) = match first {
        Some(held) if own.context.has_block_contents => (held.text.clone(), true),
        _ => (plain(&held.text_string), false),
    };
    let number = counted(&text).filter(|_| field.next().is_none())?;
    let height = if held.text_height > 0.0 {
        held.text_height
    } else {
        own.text_height * own.scale_factor
    };
    let spot = |at: Vector3| P2::new(at.x, at.y);
    let wires: Vec<Wire> = held
        .leader_roots
        .iter()
        .flat_map(|root| root.lines.iter().map(move |line| (root, line)))
        .filter_map(|(root, line)| {
            Some(Wire {
                handle: own.common.handle,
                within: None,
                spots: vec![spot(*line.points.first()?), spot(root.connection_point)],
                hook: false,
            })
        })
        .collect();
    let knee = wires.first()?.spots.last().copied()?;
    let wide = broad(&text, height);
    let (at, half) = if block {
        let at = spot(held.block_content_location);
        (at, (at.x - knee.x).abs().max(height))
    } else {
        let way = held.leader_roots.first()?.direction.x;
        let side: f64 = if way < 0.0 { -1.0 } else { 1.0 };
        let reach = held.leader_roots.first()?.landing_distance + held.landing_gap.max(0.0);
        let half = reach + wide / 2.0;
        (P2::new(side.mul_add(half, knee.x), knee.y), half)
    };
    Some(Balloon {
        number,
        at,
        half,
        height,
        round: block,
        tips: wires
            .iter()
            .filter_map(|own| own.spots.first().copied())
            .collect(),
        hold: Hold::Callout(own.common.handle),
        body: vec![own.common.handle],
        wires,
        owner: own.common.owner_handle,
    })
}

pub(super) fn balloons(doc: &CadDocument) -> Vec<Balloon> {
    let spaces = spaces(doc);
    let used = used(doc);
    let mut sheets: BTreeMap<Handle, Parts> = BTreeMap::new();
    let shown = || {
        doc.entities()
            .filter(|own| !own.common().invisible && spaces.contains(&own.common().owner_handle))
    };
    for entity in shown() {
        let sheet = sheets.entry(entity.common().owner_handle).or_default();
        sheet.add(entity, Pose::STILL, None);
    }
    let mut out = Vec::new();
    for entity in shown() {
        let owner = entity.common().owner_handle;
        let Some(all) = sheets.get(&owner) else {
            continue;
        };
        let handle = entity.common().handle;
        let plate = match entity {
            EntityType::Insert(own) => {
                let count = used.get(&own.block_name.to_ascii_lowercase());
                out.extend(insert(doc, own, all, count.copied().unwrap_or(1)));
                continue;
            }
            EntityType::MultiLeader(own) => {
                out.extend(callout(own));
                continue;
            }
            EntityType::Text(own) => Hand::STILL.text(own),
            EntityType::MText(own) => Hand::STILL.lines(own),
            _ => continue,
        };
        let Some(number) = counted(&plate.text).filter(|_| plate.level) else {
            continue;
        };
        let mark = Mark {
            number,
            middle: middle(plate.area),
            wide: plate.area.wide(),
            height: plate.height,
            hold: Hold::Text(handle),
            body: vec![handle],
        };
        let near = nearby(all, mark.middle, 4.0 * mark.height);
        out.extend(pointed(mark, &near, owner));
    }
    out
}
