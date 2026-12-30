use std::f64::consts::PI;

use arc_machine::Node;
use arc_kernel::solid::{Body, Leaf, V3};

pub(crate) use crate::ink::flat::{Box2, P2};
use crate::project::part::axle;
pub(crate) use crate::project::part::axle::Axle;
pub(crate) use crate::layout::table::block::kinds;
use crate::project::view::camera::Camera;
use crate::project::view::keep::{axis, sunk};
use crate::project::view::look::Shot;
use crate::project::view::open::{Piece, Spot};
use crate::project::view::share::share;
use crate::project::view::sight::Plane;

const FAR: f64 = 1e5;
const FLAT: f64 = 1e-3;
const VEILED: usize = 14;
const AHEAD: f64 = 12.0;
const CROWD: f64 = 2.0;
const STEPS: u32 = 96;
const WAVES: u32 = 48;
const PAD: f64 = 0.5;
const BESIDE: f64 = 1.0;

struct Bar {
    middle: V3,
    way: V3,
    half: f64,
    core: Leaf,
}

struct Seat {
    body: usize,
    view: usize,
    ahead: f64,
    r: f64,
    ring: Vec<P2>,
    veil: Vec<usize>,
    beside: f64,
}

pub(crate) type Known<'a> = (&'a [bool], &'a [(String, Camera)], &'a [Axle]);

struct Scene<'a> {
    axles: &'a [Axle],
    bodies: &'a [Body],
    fixed: &'a [bool],
    views: &'a [(String, Camera)],
    given: &'a [Spot],
}

fn span(leaf: &Leaf, way: V3) -> (f64, f64) {
    let ends = leaf.shape.bounds().corners();
    let along = ends.map(|p| way.dot(leaf.pose.apply(p)));
    (
        along.into_iter().fold(f64::MAX, f64::min),
        along.into_iter().fold(f64::MIN, f64::max),
    )
}

fn bar(body: &Body) -> Option<Bar> {
    let way = axis(body)?;
    let first = body.leaves.iter().find(|leaf| !leaf.cut)?;
    let solid = || body.leaves.iter().filter(|leaf| !leaf.cut);
    let around = solid()
        .map(|leaf| leaf.shape.bounds().moved(&first.back.then(&leaf.pose)))
        .reduce(|a, b| a.joined(&b))?;
    let middle = first.pose.apply(around.middle());
    let (low, high) = solid()
        .map(|leaf| span(leaf, way))
        .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))?;
    let side = way.normal();
    let wide = |leaf: &Leaf| {
        let (a, b) = span(leaf, side);
        b - a
    };
    let long = solid().filter(|leaf| {
        let (a, b) = span(leaf, way);
        b - a > 0.4 * (high - low)
    });
    let core = long.min_by(|a, b| wide(a).total_cmp(&wide(b)))?;
    Some(Bar {
        middle: middle + way * (f64::midpoint(low, high) - way.dot(middle)),
        way,
        half: (high - low) / 2.0,
        core: core.clone(),
    })
}

fn step(index: u32, count: u32) -> f64 {
    f64::from(index) / f64::from(count)
}

impl Scene<'_> {
    fn hosts(&self, index: usize) -> Vec<usize> {
        let Some(own) = self.bodies.get(index) else {
            return Vec::new();
        };
        let around = bar(own).map_or_else(Vec::new, |bar| {
            let side = bar.way.normal();
            let (low, high) = span(&bar.core, side);
            let off = side * (high - low).mul_add(0.625, PAD);
            let along = (0..=STEPS).map(|index| 2.0f64.mul_add(step(index, STEPS), -1.0));
            let along = along.map(|t| bar.middle + bar.way * ((bar.half - PAD) * t));
            along.flat_map(|p| [p + off, p - off]).collect()
        });
        let held = |body: &Body| {
            let spots = around.iter().filter(|p| body.contains(**p));
            sunk(own, body) || spots.count() > 1
        };
        let others = self.bodies.iter().zip(self.fixed).enumerate();
        others
            .filter(|(other, (body, fixed))| *other != index && !**fixed && held(body))
            .map(|(other, _)| other)
            .collect()
    }

    fn seat(
        &self,
        (index, view): (usize, usize),
        (bar, hosts): (&Bar, &[usize]),
        margin: Option<f64>,
    ) -> Option<Seat> {
        let camera = self.views.get(view)?.1;
        if bar.way.dot(camera.toward).abs() > FLAT {
            return None;
        }
        let side = camera.toward.cross(bar.way).unit();
        let (low, high) = span(&bar.core, side);
        let r = (high - low) / 2.0;
        let edge = margin.unwrap_or(1.6 * r) + r;
        let near = 1.25f64.mul_add(r, PAD);
        let held = |p: V3| {
            let mut hosts = hosts.iter().filter_map(|host| self.bodies.get(*host));
            hosts.any(|host| host.contains(p))
        };
        let limit = 2.4f64.mul_add(r, bar.half);
        let at = |index: u32| (2.0 * limit).mul_add(step(index, STEPS), -limit);
        let inside: Vec<(f64, bool, bool)> = (0..=STEPS)
            .map(|index| {
                let p = bar.middle + bar.way * at(index);
                (at(index), held(p + side * near), held(p - side * near))
            })
            .filter(|(_, left, right)| *left || *right)
            .collect();
        let both = inside.iter().filter(|(_, left, right)| *left && *right);
        let (count, both) = (inside.len(), both.count());
        let (near_end, far_end) = span(&bar.core, camera.toward);
        let deep = far_end - near_end;
        let round = 2.0f64.mul_add(-r, deep).abs() < 0.4 * r;
        if count < 3 || (round && 2 * both < count) || (!round && 2 * both > count) {
            return None;
        }
        let from = inside.first()?.0;
        let to = inside.last()?.0;
        let open = |t: f64| if t.abs() >= limit - 1e-6 { 0.0 } else { PAD };
        let (from, to) = (from - open(from), to + open(to));
        let (ahead, veil) = self.ahead((index, hosts), &camera, &|s, t| {
            bar.middle + side * (edge * s) + bar.way * (to - from).mul_add(t, from)
        })?;
        if !round && ahead > AHEAD * r {
            return None;
        }
        let place = |s: f64, t: f64| camera.flat(bar.middle + side * s + bar.way * t);
        let mut ring = Vec::new();
        let swell =
            |u: f64, turn: f64| edge * 0.09f64.mul_add(2.6f64.mul_add(PI * u, turn).sin(), 1.0);
        for index in 0..=WAVES {
            let u = step(index, WAVES);
            ring.push(place(swell(u, 0.4), (to - from).mul_add(u, from)));
        }
        for index in 1..WAVES {
            let u = step(index, WAVES);
            let s = 2.0f64.mul_add(-u, 1.0) * edge;
            ring.push(place(s, 0.25f64.mul_add(r * (PI * u).sin(), to)));
        }
        for index in 0..=WAVES {
            let u = step(index, WAVES);
            ring.push(place(-swell(u, 1.9), (from - to).mul_add(u, to)));
        }
        for index in 1..WAVES {
            let u = step(index, WAVES);
            let s = 2.0f64.mul_add(u, -1.0) * edge;
            ring.push(place(s, (-0.25f64).mul_add(r * (PI * u).sin(), from)));
        }
        let beside = self.beside(index, &camera, &ring);
        Some(Seat {
            body: index,
            view,
            ahead,
            r,
            ring,
            veil,
            beside,
        })
    }

    fn ahead(
        &self,
        (index, hosts): (usize, &[usize]),
        camera: &Camera,
        place: &dyn Fn(f64, f64) -> V3,
    ) -> Option<(f64, Vec<usize>)> {
        let mut most: f64 = 0.0;
        let (mut veil, mut hidden) = (Vec::new(), 0);
        for i in 0..5 {
            for j in 0..7 {
                let p = place(step(2 * i + 1, 5) - 1.0, (step(j, 6)).mul_add(0.96, 0.02));
                let from = p + camera.toward * FAR;
                let first = self
                    .bodies
                    .iter()
                    .enumerate()
                    .filter_map(|(other, body)| {
                        let spans = body.spans(from, -camera.toward);
                        spans.first().map(|span| (other, FAR - span.0))
                    })
                    .filter(|(other, _)| *other != index)
                    .max_by(|a, b| a.1.total_cmp(&b.1));
                let Some((other, high)) = first.filter(|(_, high)| *high > PAD) else {
                    continue;
                };
                if hosts.contains(&other) {
                    most = most.max(high);
                } else if !self.mated(index, other) {
                    if self.fixed.get(other) == Some(&true) {
                        return None;
                    }
                    hidden += 1;
                    if !veil.contains(&other) {
                        veil.push(other);
                    }
                }
            }
        }
        (hidden <= VEILED).then_some((most, veil))
    }

    fn beside(&self, index: usize, camera: &Camera, ring: &[P2]) -> f64 {
        let room = Box2::around(ring.iter().copied());
        let middle = |index: usize| self.bodies.get(index)?.bounds().map(|b| b.middle());
        let deep = middle(index).map_or(0.0, |at| camera.toward.dot(at));
        let pairs = self.bodies.iter().zip(self.fixed).enumerate();
        let near = pairs.filter(|(other, (body, fixed))| {
            let Some(bounds) = body.bounds().filter(|_| **fixed && *other != index) else {
                return false;
            };
            let flat = Box2::around(bounds.corners().map(|p| camera.flat(p)));
            let high = bounds.corners().map(|p| camera.toward.dot(p));
            let meets = matches!((room, flat), (Some(a), Some(b)) if a.meets(b));
            meets && high.into_iter().fold(f64::MIN, f64::max) > deep && !self.mated(index, *other)
        });
        near.fold(0.0, |sum, _| sum + 1.0)
    }

    fn mated(&self, index: usize, other: usize) -> bool {
        let pair = (self.bodies.get(index), self.bodies.get(other));
        let (Some(own), Some(body)) = pair else {
            return false;
        };
        let (Some(bar), Some(around)) = (bar(own), body.bounds()) else {
            return false;
        };
        let off = around.middle() - bar.middle;
        self.fixed.get(other) == Some(&true) && (off - bar.way * bar.way.dot(off)).size() < 1.0
    }

    fn taken(&self, seat: &Seat) -> bool {
        let Some((name, camera)) = self.views.get(seat.view) else {
            return true;
        };
        let mut given = self.given.iter().filter(|spot| spot.shows(name));
        given.any(|spot| {
            let piece = spot.piece(camera, 0.0);
            seat.ring.iter().any(|p| piece.holds(*p))
        })
    }

    fn shown(&self, bar: &Bar, r: f64) -> bool {
        self.views.iter().any(|(name, camera)| {
            let flat = |at: V3| {
                bar.way.dot(camera.toward).abs() < FLAT
                    && camera.toward.dot(bar.middle - at).abs() < r / 2.0
            };
            if name.starts_with("section") && flat(axle::best(self.axles, camera.toward).0.at) {
                return true;
            }
            let mut given = self.given.iter().filter(|spot| spot.shows(name));
            given.any(|spot| {
                flat(spot.around.middle()) && spot.piece(camera, 0.0).holds(camera.flat(bar.middle))
            })
        })
    }

    fn seats(&self, kind: &[usize], margin: Option<f64>) -> (Vec<Seat>, bool) {
        let found = share(kind, |index| {
            let Some(bar) = self.bodies.get(*index).and_then(bar) else {
                return (Vec::new(), false);
            };
            let (low, high) = span(&bar.core, bar.way.normal());
            let shown = self.shown(&bar, (high - low) / 2.0);
            let hosts = self.hosts(*index);
            let views = (0..self.views.len()).filter(|view| {
                let cut = |(name, _): &(String, Camera)| name.starts_with("section");
                !hosts.is_empty() && self.views.get(*view).is_some_and(|view| !cut(view))
            });
            let seats = views.filter_map(|view| self.seat((*index, view), (&bar, &hosts), margin));
            (seats.collect(), shown)
        });
        let shown = found.iter().any(|(_, shown)| *shown);
        (
            found.into_iter().flat_map(|(seats, _)| seats).collect(),
            shown,
        )
    }

    fn spot(&self, seat: &Seat) -> Option<Spot> {
        let body = self.bodies.get(seat.body)?;
        let path = body.path.split('#').next().unwrap_or("").to_owned();
        let name = self.views.get(seat.view)?.0.clone();
        let veil = seat.veil.iter().filter_map(|index| self.bodies.get(*index));
        let ring = (seat.ring.clone(), veil.cloned().collect());
        Some(Spot::ringed((body.bounds()?, path), name, ring))
    }

    fn named(&self, spot: &Spot) -> Option<Spot> {
        let kind: Vec<usize> = (0..self.bodies.len())
            .filter(|index| {
                let path = self.bodies.get(*index).map(|body| body.path.as_str());
                let path = path.and_then(|path| path.split('#').next()).unwrap_or("");
                path.strip_prefix(spot.path.as_str())
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
            })
            .filter(|index| self.fixed.get(*index) == Some(&true))
            .collect();
        let (seats, _) = self.seats(&kind, spot.margin);
        let wanted = |seat: &&Seat| {
            let name = self.views.get(seat.view).map(|view| view.0.as_str());
            spot.view.is_none() || spot.view.as_deref() == name
        };
        let best = seats.iter().filter(wanted);
        let best = best.min_by(|a, b| (a.ahead / a.r).total_cmp(&(b.ahead / b.r)));
        best.and_then(|seat| self.spot(seat))
    }

    fn found(&self, kinds: &[Vec<usize>]) -> Vec<Spot> {
        let mut chosen: Vec<Seat> = Vec::new();
        for kind in kinds {
            let fixed = |index: &usize| self.fixed.get(*index) == Some(&true);
            if !kind.iter().all(fixed) {
                continue;
            }
            let (seats, shown) = self.seats(kind, None);
            if shown {
                continue;
            }
            let clear = |seat: &&Seat| {
                let boxed = |ring: &[P2]| Box2::around(ring.iter().copied());
                let own = boxed(&seat.ring);
                let hit = |other: &Seat| {
                    other.view == seat.view
                        && matches!((own, boxed(&other.ring)), (Some(a), Some(b)) if a.meets(b))
                };
                !chosen.iter().any(hit) && !self.taken(seat)
            };
            let cost = |seat: &Seat| {
                let crowd = chosen.iter().filter(|other| other.view == seat.view);
                let crowd = crowd
                    .chain(seat.veil.iter().map(|_| seat))
                    .fold(seat.beside, |sum, _| sum + 1.0);
                CROWD.mul_add(crowd, seat.ahead / seat.r)
            };
            let best = seats.iter().filter(clear);
            let best = best.min_by(|a, b| cost(a).total_cmp(&cost(b)));
            let place =
                best.and_then(|best| seats.iter().position(|seat| std::ptr::eq(seat, best)));
            chosen.extend(place.and_then(|place| seats.into_iter().nth(place)));
        }
        chosen.iter().filter_map(|seat| self.spot(seat)).collect()
    }
}

pub(crate) fn named(bodies: &[Body], (fixed, views, axles): Known<'_>, spots: &mut [Spot]) {
    let scene = Scene {
        bodies,
        fixed,
        views,
        axles,
        given: &[],
    };
    for spot in spots.iter_mut().filter(|spot| spot.named) {
        if let Some(found) = scene.named(spot) {
            *spot = found;
        }
    }
}

pub(crate) fn usual(
    (root, bodies): (&Node, &[Body]),
    (fixed, views, axles): Known<'_>,
    given: &[Spot],
) -> Vec<Spot> {
    let scene = Scene {
        bodies,
        fixed,
        views,
        axles,
        given,
    };
    scene.found(&kinds(root, bodies))
}

pub(crate) fn narrowed(shot: &Shot<'_>, piece: &Piece, plane: Plane) -> Vec<Body> {
    let Some(window) = Box2::around(piece.ring.iter().copied()) else {
        return shot.bodies.to_vec();
    };
    let near = |leaf: &Leaf| {
        let flat = leaf.bounds.corners().map(|p| shot.camera.flat(p));
        let clear = leaf.cut && plane.clears(&leaf.bounds);
        !clear && Box2::around(flat).is_some_and(|flat| flat.meets(window))
    };
    let opened: Vec<&Body> = shot
        .bodies
        .iter()
        .zip(shot.keep)
        .filter(|(body, keep)| !**keep && body.bounds().is_some_and(|own| !plane.clears(&own)))
        .map(|(body, _)| body)
        .collect();
    let buried = |leaf: &Leaf| {
        let (middle, size) = (leaf.bounds.middle(), leaf.bounds.size());
        let Camera { right, up, .. } = shot.camera;
        let held = |p: V3| opened.iter().any(|body| body.contains(p));
        [right, up].into_iter().any(|way| {
            let half = V3::new(way.x * size.x, way.y * size.y, way.z * size.z).size() / 2.0;
            let off = way * (half + BESIDE);
            held(middle + off) && held(middle - off)
        })
    };
    let narrow = |(body, keep): (&Body, &bool)| {
        let mut body = body.clone();
        if !body.leaves.iter().any(|leaf| !leaf.cut && near(leaf)) {
            body.leaves.clear();
        } else if !keep {
            body.leaves.retain(near);
        } else if body.bounds().is_some_and(|own| plane.clears(&own)) {
            body.leaves.retain(|leaf| leaf.cut || !buried(leaf));
        }
        body
    };
    shot.bodies.iter().zip(shot.keep).map(narrow).collect()
}
