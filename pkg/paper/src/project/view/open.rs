mod beside;
mod blend;
mod border;
mod edge;
mod loose;
mod mask;
mod spot;
mod unmask;
mod route;
mod wanted;

use std::f64::consts::TAU;

use arc_kernel::solid::{Body, Box3, V3};

pub(crate) use crate::project::view::open::spot::{Mode, Spot, broken, matches_prefix};
pub(crate) use crate::project::view::open::beside::joined;
pub(crate) use crate::project::view::open::loose::settled;
pub(crate) use crate::project::view::open::route::route;
pub(crate) use crate::project::view::open::unmask::unmask;

pub(crate) use crate::ink::flat::{Box2, Ink, P2, Path2, Stroke, bows};
use crate::project::view::camera::Camera;
use crate::project::view::detail::{clipped, sifted};
use crate::project::view::keep::kept;
use crate::project::view::section::{Loop, loops};
use crate::project::view::sight::{Glimpse, Plane, Seen, Trace};

const EDGE: f64 = 1e-6;
const BOW: u32 = 48;
const RIMS: u32 = 8;
const RIM: f64 = 0.03;
const SPOTS: u32 = 12;
const FAR: f64 = 1e4;
const SHAVED: f64 = 0.02;
const LOOSE: f64 = 0.8;

#[derive(Clone, Debug)]
pub(crate) struct Piece {
    pub(crate) plane: Option<Plane>,
    pub(crate) ring: Vec<P2>,
    slack: f64,
    parity: bool,
    reach: Option<Box2>,
    veil: Vec<Body>,
    camera: Camera,
    edges: Vec<Path2>,
    exclude: Vec<String>,
    sliced: Vec<bool>,
    corners: Vec<P2>,
    breaks: Vec<Path2>,
    laid: Vec<(P2, P2)>,
    target: String,
    masks: Vec<Vec<P2>>,
    want: Vec<Box2>,
    names: Vec<(String, Box3)>,
    marks: Vec<P2>,
    stops: Vec<border::Stop>,
    short: bool,
}

fn part(seen: &Glimpse, held: &dyn Fn(P2) -> bool) -> Glimpse {
    let spots = seen.spots.iter().copied();
    let spots: Vec<P2> = spots.filter(|p| held(*p)).collect();
    let count = |spots: &[P2]| spots.iter().fold(0.0, |sum: f64, _| sum + 1.0);
    Glimpse {
        area: seen.area * count(&spots) / count(&seen.spots).max(1.0),
        spots,
    }
}

fn within(ring: &[P2], reach: Option<Box2>, p: P2) -> bool {
    let wide = |r: Box2| p.x < r.low.x - EDGE || p.x > r.high.x + EDGE;
    if reach.is_some_and(|r| p.y < r.low.y || p.y >= r.high.y || wide(r)) {
        return false;
    }
    let next = ring.iter().cycle().skip(1);
    let crossed = ring.iter().zip(next).filter(|(a, b)| {
        (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x)
    });
    crossed.count() % 2 == 1
}

fn around(ring: &Loop) -> Vec<Path2> {
    let mut closed = ring.clone();
    closed.extend(ring.first().copied());
    bows(&closed).collect()
}

impl Piece {
    fn plain(plane: Option<Plane>, ring: Vec<P2>, slack: f64, camera: Camera) -> Self {
        let parity = !mask::is_convex_2d(&ring);
        Self {
            plane,
            ring,
            slack,
            parity,
            reach: None,
            veil: Vec::new(),
            camera,
            edges: Vec::new(),
            exclude: Vec::new(),
            sliced: Vec::new(),
            corners: Vec::new(),
            breaks: Vec::new(),
            laid: Vec::new(),
            target: String::new(),
            masks: Vec::new(),
            want: Vec::new(),
            names: Vec::new(),
            marks: Vec::new(),
            stops: Vec::new(),
            short: false,
        }
    }

    pub(crate) fn wanted(
        plane: Option<Plane>,
        want: Vec<Box2>,
        names: Vec<(String, Box3)>,
        camera: Camera,
        exclude: Vec<String>,
    ) -> Self {
        Self {
            exclude,
            want,
            names,
            ..Self::plain(plane, Vec::new(), 0.0, camera)
        }
        .scaled(0.1)
    }

    pub(crate) fn scaled(mut self, scale: f64) -> Self {
        if let Some(room) = wanted::room(&self.want, scale) {
            self.ring = oblong(room.low, room.high);
            self.reach = Some(room);
            self.parity = false;
        }
        self
    }

    pub(crate) fn with_exclude(
        plane: Option<Plane>,
        ring: Vec<P2>,
        slack: f64,
        camera: Camera,
        exclude: Vec<String>,
    ) -> Self {
        Self {
            exclude,
            ..Self::plain(plane, ring, slack, camera)
        }
    }

    pub(crate) fn with_corners(
        plane: Option<Plane>,
        ring: Vec<P2>,
        corners: Vec<P2>,
        reach: Option<Box2>,
        camera: Camera,
        exclude: Vec<String>,
        target: String,
    ) -> Self {
        Self {
            reach,
            exclude,
            corners,
            target,
            ..Self::plain(plane, ring, 0.0, camera)
        }
    }

    pub(crate) fn ringed(
        plane: Option<Plane>,
        ring: Vec<P2>,
        reach: Option<Box2>,
        veil: Vec<Body>,
        camera: Camera,
        exclude: Vec<String>,
    ) -> Self {
        Self {
            reach,
            veil,
            exclude,
            ..Self::plain(plane, ring, 0.0, camera)
        }
    }

    pub(crate) fn shaped(&self, solid: &dyn Fn(P2) -> bool, scale: f64) -> Self {
        let mut out = self.clone();
        if let Some(ring) = wanted::shape(&self.want, solid, scale) {
            out.reach = Box2::around(ring.iter().copied());
            out.ring = ring;
        }
        out
    }

    fn meets(&self, body: &Body, camera: &Camera, p: P2) -> bool {
        let one = std::slice::from_ref(body);
        self.plane.is_some_and(|plane| {
            unmask::on_plane_solid(one, &[true], camera, plane, p)
                || unmask::in_front(one, &[true], camera, plane, p)
        })
    }

    fn hosts<'a>(
        &self,
        named: &[P2],
        (bodies, active): (&'a [Body], &[bool]),
        camera: &Camera,
    ) -> Vec<&'a Body> {
        let spots: Vec<P2> = Box2::around(named.iter().copied()).map_or_else(Vec::new, |area| {
            let step = |index: u32| (f64::from(index) + 0.5) / f64::from(SPOTS);
            let across = area.high.x - area.low.x;
            let tall = area.high.y - area.low.y;
            let row = |j: u32| {
                (0..SPOTS).map(move |i| area.low.shift(across * step(i), tall * step(j)))
            };
            (0..SPOTS).flat_map(row).collect()
        });
        let crossed = |body: &Body| {
            self.plane.zip(body.bounds()).is_some_and(|(plane, area)| plane.holds(&area))
        };
        bodies
            .iter()
            .zip(active)
            .filter(|(body, active)| **active && crossed(body))
            .map(|(body, _)| body)
            .filter(|body| spots.iter().any(|p| self.meets(body, camera, *p)))
            .collect()
    }

    fn named(&self, bodies: &[Body], camera: &Camera) -> Vec<P2> {
        let mut out = Vec::new();
        for (name, area) in &self.names {
            let leaves = bodies.iter().flat_map(|body| {
                let own = spot::matches_prefix(&body.path, name);
                body.leaves.iter().filter(move |leaf| own || spot::matches_prefix(&leaf.path, name))
            });
            let known = out.len();
            for leaf in leaves.filter(|leaf| area.holds(leaf.bounds.middle(), SHAVED)) {
                let edges = leaf.edges().into_iter();
                out.extend(edges.flat_map(|edge| {
                    (0..=RIMS).map(move |index| edge.at(f64::from(index) / f64::from(RIMS)))
                }));
            }
            if out.len() == known {
                out.extend(area.corners());
            }
        }
        out.into_iter().map(|p| camera.flat(p)).collect()
    }

    pub(crate) fn short(&self) -> Option<&str> {
        self.short.then(|| self.names.first().map(|(name, _)| name.as_str())).flatten()
    }

    pub(crate) fn is_wanted(&self) -> bool {
        !self.want.is_empty()
    }

    fn refined(
        &self,
        bodies: &[Body],
        camera: &Camera,
        (solid, active): (&dyn Fn(P2) -> bool, &[bool]),
        steps: &Steps,
        scale: f64,
    ) -> Self {
        let mut out = self.clone();
        if !self.names.is_empty() {
            let named = self.named(bodies, camera);
            let hosts = self.hosts(&named, (bodies, active), camera);
            let home = |p: P2| hosts.iter().any(|body| self.meets(body, camera, p));
            let ends = |p: P2, past: P2| {
                let from = camera.right * past.x + camera.up * past.y - camera.toward * FAR;
                steps.on(p) || hosts.iter().all(|body| body.spans(from, camera.toward).is_empty())
            };
            let ground = border::Ground { home: &home, solid, ends: &ends };
            let found = border::border(&named, &ground, &self.stops, scale);
            out.marks = named;
            out.short = found.as_ref().is_some_and(|found| !found.whole);
            out.corners = found.map_or_else(Vec::new, |found| found.ring);
        }
        if out.corners.len() < 3 {
            return out;
        }
        let shaped = edge::shape(&out.corners, &out.target, bodies, camera, solid, steps, scale);
        let reach = Box2::around(shaped.ring.iter().copied());
        out.ring = shaped.ring;
        out.breaks = shaped.breaks;
        out.laid = shaped.laid;
        out.reach = reach;
        out
    }

    fn laid_on(&self, p: P2) -> bool {
        self.laid.iter().any(|side| lies(p, *side))
    }

    fn sides(&self) -> Vec<(P2, P2)> {
        let next = self.corners.iter().cycle().skip(1);
        self.corners.iter().copied().zip(next.copied()).collect()
    }

    fn break_paths(&self) -> Vec<Path2> {
        if !self.corners.is_empty() {
            return self.breaks.clone();
        }
        let mut ring = self.ring.clone();
        ring.extend(self.ring.first().copied());
        vec![Path2::Poly(ring)]
    }

    pub(crate) fn excludes(&self, path: &str) -> bool {
        self.exclude
            .iter()
            .any(|prefix| spot::matches_prefix(path, prefix))
    }

    pub(crate) fn set_sliced(&mut self, sliced: Vec<bool>) {
        self.sliced = sliced;
    }

    fn cuts_whole(&self, index: usize) -> bool {
        self.sliced.get(index).copied().unwrap_or(false)
    }

    fn overrides(&self) -> bool {
        self.sliced.iter().any(|flag| *flag)
    }

    fn fixed_for(&self, bodies: &[Body], fixed: &[bool]) -> Vec<bool> {
        bodies
            .iter()
            .zip(fixed)
            .enumerate()
            .map(|(index, (body, is_fixed))| {
                self.excludes(&body.path) || (*is_fixed && !self.cuts_whole(index))
            })
            .collect()
    }

    pub(crate) const fn reach(&self) -> Option<Box2> {
        self.reach
    }

    pub(crate) fn holds(&self, p: P2) -> bool {
        if self.reach.is_some() || self.parity {
            return within(&self.ring, self.reach, p) && !self.veiled(p);
        }
        let next = self.ring.iter().cycle().skip(1);
        let deep = self.ring.iter().zip(next).map(|(a, b)| {
            let side = a.way(*b).left();
            P2::new(p.x - a.x, p.y - a.y).dot(side)
        });
        let deep = deep.fold(f64::MAX, f64::min);
        deep > self.slack
    }

    pub(crate) fn bare(&self, p: P2) -> bool {
        self.holds(p) && !mask::covers(&self.masks, p)
    }

    fn veiled(&self, p: P2) -> bool {
        let Some(plane) = self.plane.filter(|_| !self.veil.is_empty()) else {
            return false;
        };
        let Camera { right, up, toward } = self.camera;
        let at = right * p.x + up * p.y + toward * toward.dot(plane.at);
        self.veil.iter().any(|body| body.blocks(at, toward))
    }

    fn rim(&self, p: P2) -> bool {
        if self.veil.is_empty() || !within(&self.ring, self.reach, p) {
            return false;
        }
        let turn = |index: u32| TAU * f64::from(index) / f64::from(RIMS);
        let mut hid = (0..RIMS).map(|index| self.veiled(p.polar(RIM, turn(index))));
        let first = hid.next();
        hid.any(|hid| Some(hid) != first)
    }

    fn edged(&self, strokes: &[Stroke]) -> Self {
        let mut out = self.clone();
        if self.veil.is_empty() {
            return out;
        }
        let thick = strokes.iter().filter(|stroke| stroke.ink == Ink::Outline);
        let same = |a: &Path2, b: &Path2| {
            let met = |s: f64, t: f64| a.at(s).to(b.at(t)) < SHAVED;
            met(0.5, 0.5) && (met(0.0, 0.0) || met(0.0, 1.0))
        };
        for path in thick.flat_map(|stroke| clipped(&stroke.path, &|p| self.rim(p))) {
            if !out.edges.iter().any(|known| same(known, &path)) {
                out.edges.push(path);
            }
        }
        out
    }

    fn faces(&self, found: &[Loop]) -> Vec<Loop> {
        let paths: Vec<Path2> = found.iter().flat_map(around).collect();
        let step = |index: u32| f64::from(index) / f64::from(BOW);
        let rings: Vec<Vec<P2>> = found
            .iter()
            .map(|ring| {
                let bows = around(ring).into_iter();
                bows.flat_map(|bow| {
                    let count = if matches!(bow, Path2::Line(..)) {
                        1
                    } else {
                        BOW
                    };
                    (0..count).map(move |index| bow.at(step(index * BOW / count)))
                })
                .collect()
            })
            .collect();
        let solid = |p: P2| rings.iter().filter(|ring| within(ring, None, p)).count() % 2 == 1;
        let clip_segs = mask::ring_segments(std::slice::from_ref(&self.ring));
        let r_segs = mask::ring_segments(&rings);
        let ccw = mask::signed_area(&self.ring) >= 0.0;
        let mut out: Vec<Path2> = Vec::new();
        for path in &paths {
            match path {
                Path2::Line(a, b) if self.veil.is_empty() => {
                    for (p0, p1) in mask::inside_spans(*a, *b, &self.ring, &clip_segs) {
                        out.push(Path2::Line(p0, p1));
                    }
                }
                _ => out.extend(clipped(path, &|p| self.holds(p))),
            }
        }
        let next = self.ring.iter().cycle().skip(1);
        for (a, b) in self.ring.iter().zip(next) {
            let left = a.way(*b).left();
            let inward = if ccw { left } else { P2::new(-left.x, -left.y) };
            for (p0, p1) in mask::solid_spans(*a, *b, inward, &rings, &r_segs) {
                if self.veil.is_empty() {
                    out.push(Path2::Line(p0, p1));
                } else {
                    out.extend(sifted(&Path2::Line(p0, p1), BOW / 2, &|p| !self.veiled(p)));
                }
            }
        }
        for path in &self.edges {
            out.extend(clipped(path, &solid));
        }
        loops(&out)
    }

    fn patch(&self, out: &mut Vec<Glimpse>, made: &[Glimpse]) {
        out.resize(made.len().max(out.len()), Glimpse::default());
        for (known, made) in out.iter_mut().zip(made) {
            let own = part(made, &|p| self.holds(p));
            *known = part(known, &|p| !self.holds(p));
            known.area += own.area;
            known.spots.extend(own.spots);
        }
    }
}

fn lies(p: P2, (a, b): (P2, P2)) -> bool {
    let off = P2::new(p.x - a.x, p.y - a.y);
    let way = a.way(b);
    let along = off.dot(way);
    along >= -SHAVED && along <= a.to(b) + SHAVED && way.left().dot(off).abs() <= SHAVED
}

fn oblong(low: P2, high: P2) -> Vec<P2> {
    vec![low, P2::new(high.x, low.y), high, P2::new(low.x, high.y)]
}

fn reached(reach: &Box3, camera: &Camera) -> (P2, P2) {
    let wide = reach.size().size() + 10.0;
    let middle = camera.flat(reach.middle());
    (middle.shift(-wide, -wide), middle.shift(wide, wide))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Side {
    Upper,
    Lower,
}

pub(crate) fn half(reach: &Box3, camera: &Camera, side: Side) -> Vec<Piece> {
    let (low, high) = reached(reach, camera);
    let plane = Some(Plane {
        at: V3::default(),
        toward: camera.toward,
    });
    let (lower, upper) = match side {
        Side::Upper => (None, plane),
        Side::Lower => (plane, None),
    };
    vec![
        Piece::plain(lower, oblong(low, P2::new(high.x, 0.0)), EDGE, *camera),
        Piece::plain(upper, oblong(P2::new(low.x, 0.0), high), EDGE, *camera),
    ]
}

pub(crate) fn stepped(points: &[P2], reach: &Box3, camera: &Camera) -> Vec<Piece> {
    let (low, high) = reached(reach, camera);
    let mid_up = camera.up.dot(reach.middle());
    let runs: Vec<(P2, P2)> = points
        .chunks(2)
        .filter_map(|pair| match pair {
            [a, b] => Some((*a, *b)),
            _ => None,
        })
        .collect();
    let last = runs.len().saturating_sub(1);
    runs.iter()
        .enumerate()
        .map(|(index, (a, b))| {
            let from = if index == 0 { low.x } else { a.x };
            let to = if index == last { high.x } else { b.x };
            let at = camera.right * a.x + camera.up * mid_up + camera.toward * (-a.y);
            Piece::plain(
                Some(Plane {
                    at,
                    toward: camera.toward,
                }),
                oblong(P2::new(from, low.y), P2::new(to, high.y)),
                -EDGE,
                *camera,
            )
        })
        .collect()
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Made {
    pub(crate) strokes: Vec<Stroke>,
    pub(crate) traces: Vec<Trace>,
    pub(crate) cut: Vec<(usize, Vec<Loop>)>,
    pub(crate) tips: Vec<Glimpse>,
    pub(crate) windows: Vec<Piece>,
}

impl Made {
    pub(crate) fn new(seen: Seen) -> Self {
        let cut = seen.cut.iter();
        Self {
            cut: cut.map(|(body, faces)| (*body, loops(faces))).collect(),
            strokes: seen.strokes,
            traces: seen.traces,
            tips: seen.tips,
            windows: Vec::new(),
        }
    }
}

pub(crate) use crate::project::view::open::blend::blend;
use crate::project::view::open::blend::blend_with;
use crate::project::view::open::edge::Steps;

pub(crate) fn mend(
    plain: Made,
    piece: &Piece,
    (bodies, opened, whole_kept): (&[Body], &[bool], &[bool]),
    (camera, plane): (&Camera, Plane),
    made: &Made,
    scale: f64,
) -> Made {
    let only_cut = plain.strokes.is_empty() && plain.cut.is_empty();
    let solid = |p: P2| {
        unmask::on_plane_solid(bodies, opened, camera, plane, p)
            || (!only_cut && unmask::in_front(bodies, opened, camera, plane, p))
    };
    let mut piece = piece.refined(bodies, camera, (&solid, opened), &Steps::default(), scale);
    let ring_box = piece
        .reach
        .or_else(|| Box2::around(piece.ring.iter().copied()));
    piece.masks = mask::silhouettes(bodies, whole_kept, ring_box, plane, camera);
    let mut out = Made {
        cut: plain.cut,
        tips: plain.tips,
        strokes: Vec::new(),
        traces: [made.traces.as_slice(), &plain.traces].concat(),
        windows: plain.windows,
    };
    piece.patch(&mut out.tips, &made.tips);
    let inside = |p: P2| piece.holds(p);
    let outside = |p: P2| !piece.holds(p);
    let mut keep = |path: &Path2, ink: Ink, held: &dyn Fn(P2) -> bool| {
        let parts = clipped(path, held).into_iter();
        out.strokes.extend(parts.map(|path| Stroke { ink, path }));
    };
    for stroke in &plain.strokes {
        keep(&stroke.path, stroke.ink, &outside);
    }
    for stroke in &made.strokes {
        keep(&stroke.path, stroke.ink, &inside);
    }
    let break_solid = |p: P2| !mask::covers(&piece.masks, p) && solid(p);
    for path in piece.break_paths() {
        keep(&path, Ink::Thin, &break_solid);
    }
    let faces = made.cut.iter();
    for (body, found) in faces.filter(|(body, _)| opened.get(*body) == Some(&true)) {
        let held = mask::subtract(&piece.faces(found), &piece.masks);
        if !held.is_empty() {
            out.cut.push((*body, held));
        }
    }
    out
}

fn solid_at(piece: &Piece, camera: &Camera, (bodies, active): (&[Body], &[bool]), p: P2) -> bool {
    if piece.veiled(p) {
        return false;
    }
    if let Some(plane) = piece.plane {
        return unmask::on_plane_solid(bodies, active, camera, plane, p)
            || unmask::in_front(bodies, active, camera, plane, p);
    }
    let from = camera.right * p.x + camera.up * p.y - camera.toward * FAR;
    bodies
        .iter()
        .any(|body| !piece.excludes(&body.path) && !body.spans(from, camera.toward).is_empty())
}

pub(crate) fn cover(
    plain: Made,
    pieces: &[Piece],
    camera: &Camera,
    (bodies, fixed, veils): (&[Body], &[bool], &[Option<Vec<Body>>]),
    scale: f64,
    take: blend::TakeIndexed<'_>,
) -> Made {
    if pieces.is_empty() {
        return plain;
    }
    let fixed_sets: Vec<Vec<bool>> = pieces
        .iter()
        .map(|piece| piece.fixed_for(bodies, fixed))
        .collect();
    let active_sets: Vec<Vec<bool>> = fixed_sets
        .iter()
        .map(|flags| flags.iter().map(|flag| !flag).collect())
        .collect();
    let outlines = plain.strokes.iter().filter(|stroke| stroke.ink == Ink::Outline);
    let drawn: Vec<(P2, P2)> = outlines
        .filter_map(|stroke| match stroke.path {
            Path2::Line(a, b) => Some((a, b)),
            _ => None,
        })
        .collect();
    let sides: Vec<Vec<(P2, P2)>> = pieces.iter().map(Piece::sides).collect();
    let refined = |index: usize, piece: &Piece, active: &[bool]| {
        let beside = sides.iter().enumerate().filter(|(other, _)| *other != index);
        let stops = piece.stops.iter().map(|stop| stop.line());
        let steps = Steps {
            shared: beside.flat_map(|(_, sides)| sides.clone()).chain(stops).collect(),
            drawn: drawn.clone(),
        };
        let solid = |p: P2| solid_at(piece, camera, (bodies, active), p);
        piece.refined(bodies, camera, (&solid, active), &steps, scale)
    };
    let mut shaped: Vec<Piece> = pieces
        .iter()
        .zip(&active_sets)
        .enumerate()
        .map(|(index, (piece, active))| refined(index, piece, active))
        .collect();
    let solid = |index: usize, p: P2| {
        let own = pieces.get(index).zip(active_sets.get(index));
        own.is_some_and(|(piece, active)| solid_at(piece, camera, (bodies, active), p))
    };
    let stops = beside::stops(pieces, &shaped, camera, &solid, scale);
    for (index, own) in stops.iter().enumerate().filter(|(_, own)| !own.is_empty()) {
        let Some(((piece, active), out)) =
            pieces.get(index).zip(active_sets.get(index)).zip(shaped.get_mut(index))
        else {
            continue;
        };
        let mut piece = piece.clone();
        piece.stops.clone_from(own);
        *out = refined(index, &piece, active);
    }
    beside::ends(&mut shaped, &stops);
    let pieces: Vec<Piece> = shaped
        .iter()
        .zip(&fixed_sets)
        .enumerate()
        .map(|(index, (piece, piece_fixed))| {
            let mut out = piece.edged(&plain.strokes);
            if let Some(plane) = out.plane {
                let ring_box = out.reach.or_else(|| Box2::around(out.ring.iter().copied()));
                let veil = veils.get(index).and_then(Option::as_deref).unwrap_or(bodies);
                out.masks = mask::silhouettes(veil, piece_fixed, ring_box, plane, camera);
            }
            out
        })
        .collect();
    let mut out = blend_with(&pieces, take);
    out.traces.extend_from_slice(&plain.traces);
    for (known, plain) in out.tips.iter_mut().zip(&plain.tips) {
        let rest = part(plain, &|p| !pieces.iter().any(|piece| piece.holds(p)));
        known.area += rest.area;
        known.spots.extend(rest.spots);
    }
    let made: Vec<(P2, P2)> = out
        .strokes
        .iter()
        .filter(|stroke| stroke.ink == Ink::Outline)
        .filter_map(|stroke| match stroke.path {
            Path2::Line(a, b) => Some((a, b)),
            _ => None,
        })
        .collect();
    let covered = |p: P2| made.iter().any(|side| lies(p, *side));
    for stroke in &plain.strokes {
        let edge = stroke.ink == Ink::Outline;
        let shown = |piece: &Piece, p: P2| piece.holds(p) && !(edge && piece.rim(p));
        let laid = |p: P2| edge && pieces.iter().any(|piece| piece.laid_on(p)) && !covered(p);
        let free = |p: P2| laid(p) || !pieces.iter().any(|piece| shown(piece, p));
        let parts = clipped(&stroke.path, &free).into_iter();
        out.strokes.extend(parts.map(|path| Stroke {
            ink: stroke.ink,
            path,
        }));
    }
    out.windows.clone_from(&pieces);
    let areas: Vec<Option<Box2>> = bodies
        .iter()
        .map(|body| Box2::around(body.bounds()?.corners().map(|p| camera.flat(p))))
        .collect();
    let gone_sets: Vec<Vec<bool>> = pieces
        .iter()
        .zip(&active_sets)
        .zip(&fixed_sets)
        .map(|((piece, active), held)| {
            let stays = kept(bodies, held, piece.plane);
            let own = bodies.iter().zip(active).zip(stays);
            own.map(|((body, active), stays)| *active || !(stays || piece.excludes(&body.path))).collect()
        })
        .collect();
    for (index, (piece, active)) in pieces.iter().zip(&gone_sets).enumerate() {
        let others: Vec<(&Piece, &Vec<bool>)> = pieces
            .iter()
            .zip(&active_sets)
            .enumerate()
            .filter(|(other, _)| *other != index)
            .map(|(_, pair)| pair)
            .collect();
        let solid = |p: P2| unmask::changes(piece, active, &others, camera, (bodies, &areas), p);
        for path in piece.break_paths() {
            let parts = clipped(&path, &solid)
                .into_iter()
                .filter(|part| part.length() * scale > LOOSE);
            out.strokes.extend(parts.map(|path| Stroke {
                ink: Ink::Thin,
                path,
            }));
        }
    }
    out
}
