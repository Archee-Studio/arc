mod blend;
mod edge;
mod join;
mod mask;
mod spot;
mod unmask;

use std::f64::consts::TAU;

use arc_design::{Node, Value};
use arc_solid::{Body, Box3, V3};

pub(super) use spot::{Mode, Spot, broken, matches_prefix};
pub(super) use unmask::unmask;

use super::detail::{clipped, sifted};
use crate::camera::Camera;
use crate::flat::{Box2, Ink, P2, Path2, Stroke, bows};
use crate::section::{Loop, loops};
use crate::sight::{Glimpse, Plane, Seen, Trace};

const EDGE: f64 = 1e-6;
const BOW: u32 = 48;
const RIMS: u32 = 8;
const RIM: f64 = 0.03;
const FAR: f64 = 1e4;
const SHAVED: f64 = 0.02;

#[derive(Clone, Debug)]
pub(super) struct Piece {
    pub(super) plane: Option<Plane>,
    pub(super) ring: Vec<P2>,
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
    target: String,
    masks: Vec<Vec<P2>>,
    given: Vec<Vec<P2>>,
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
            target: String::new(),
            masks: Vec::new(),
            given: Vec::new(),
        }
    }

    pub(super) fn with_exclude(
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

    #[cfg(test)]
    pub(super) fn with_reach(
        plane: Option<Plane>,
        ring: Vec<P2>,
        reach: Option<Box2>,
        camera: Camera,
        exclude: Vec<String>,
    ) -> Self {
        Self {
            reach,
            exclude,
            ..Self::plain(plane, ring, 0.0, camera)
        }
    }

    pub(super) fn with_corners(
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

    pub(super) fn ringed(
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

    fn refined(
        &self,
        bodies: &[Body],
        camera: &Camera,
        solid: &dyn Fn(P2) -> bool,
        scale: f64,
    ) -> Self {
        if self.corners.len() < 3 {
            return self.clone();
        }
        let shaped = edge::shape(&self.corners, &self.target, bodies, camera, solid, scale);
        let reach = Box2::around(shaped.ring.iter().copied());
        let mut out = self.clone();
        out.ring = shaped.ring;
        out.breaks = shaped.breaks;
        out.reach = reach;
        out
    }

    fn break_paths(&self) -> Vec<Path2> {
        if !self.corners.is_empty() {
            return self.breaks.clone();
        }
        let mut ring = self.ring.clone();
        ring.extend(self.ring.first().copied());
        vec![Path2::Poly(ring)]
    }

    pub(super) fn excludes(&self, path: &str) -> bool {
        self.exclude
            .iter()
            .any(|prefix| spot::matches_prefix(path, prefix))
    }

    pub(super) fn set_sliced(&mut self, sliced: Vec<bool>) {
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

    pub(super) const fn reach(&self) -> Option<Box2> {
        self.reach
    }

    pub(super) fn holds(&self, p: P2) -> bool {
        if mask::covers(&self.given, p) {
            return false;
        }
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

fn oblong(low: P2, high: P2) -> Vec<P2> {
    vec![low, P2::new(high.x, low.y), high, P2::new(low.x, high.y)]
}

fn reached(reach: &Box3, camera: &Camera) -> (P2, P2) {
    let wide = reach.size().size() + 10.0;
    let middle = camera.flat(reach.middle());
    (middle.shift(-wide, -wide), middle.shift(wide, wide))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Side {
    Upper,
    Lower,
}

pub(super) fn half(reach: &Box3, camera: &Camera, side: Side) -> Vec<Piece> {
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

pub(super) fn route(root: &Node) -> Result<Option<Vec<P2>>, String> {
    let Some(value) = root.hint("cad", "section_path") else {
        return Ok(None);
    };
    let wrong = |why: &str| {
        format!(
            "cad.section_path {why}; pass an even list of [along, across] length pairs seen from above, where every second step runs along and the steps between go straight across, e.g. section_path = [[0 mm, 10 mm], [40 mm, 10 mm], [40 mm, -15 mm], [90 mm, -15 mm]]"
        )
    };
    let Value::List(items) = value else {
        return Err(wrong("must be a list of [along, across] pairs"));
    };
    let place = |item: &Value| match item {
        Value::List(pair) => match pair.as_slice() {
            [x, y] => Some(P2::new(x.number()?.base, y.number()?.base)),
            _ => None,
        },
        _ => None,
    };
    let points: Option<Vec<P2>> = items.iter().map(place).collect();
    let points = points
        .filter(|points| points.len() > 1)
        .ok_or_else(|| wrong("needs at least 2 [along, across] length pairs"))?;
    if !points.len().is_multiple_of(2) {
        return Err(wrong(&format!("has {} points, which is odd", points.len())));
    }
    let bad_step = points
        .windows(2)
        .enumerate()
        .find_map(|(index, pair)| match pair {
            [a, b] if index % 2 == 0 => {
                if (a.y - b.y).abs() >= EDGE {
                    Some("has an along-step whose across coordinate changes")
                } else if b.x - a.x <= EDGE {
                    Some("has an along-step that does not increase in along")
                } else {
                    None
                }
            }
            [a, b] if (a.x - b.x).abs() >= EDGE => {
                Some("has an across-step whose along coordinate changes")
            }
            _ => None,
        });
    if let Some(why) = bad_step {
        Err(wrong(why))
    } else {
        Ok(Some(points))
    }
}

pub(super) fn stepped(points: &[P2], reach: &Box3, camera: &Camera) -> Vec<Piece> {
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
pub(super) struct Made {
    pub(super) strokes: Vec<Stroke>,
    pub(super) traces: Vec<Trace>,
    pub(super) cut: Vec<(usize, Vec<Loop>)>,
    pub(super) tips: Vec<Glimpse>,
}

impl Made {
    pub(super) fn new(seen: Seen) -> Self {
        let cut = seen.cut.iter();
        Self {
            cut: cut.map(|(body, faces)| (*body, loops(faces))).collect(),
            strokes: seen.strokes,
            traces: seen.traces,
            tips: seen.tips,
        }
    }
}

pub(super) use blend::blend;
use blend::{blend_with, held};

pub(super) fn mend(
    plain: Made,
    piece: &Piece,
    (bodies, opened, whole_kept): (&[Body], &[bool], &[bool]),
    (camera, plane): (&Camera, Plane),
    made: &Made,
    scale: f64,
) -> Made {
    let solid = |p: P2| {
        unmask::on_plane_solid(bodies, opened, camera, plane, p)
            || unmask::in_front(bodies, opened, camera, plane, p)
    };
    let mut piece = piece.refined(bodies, camera, &solid, scale);
    let ring_box = piece
        .reach
        .or_else(|| Box2::around(piece.ring.iter().copied()));
    piece.masks = mask::silhouettes(bodies, whole_kept, ring_box, plane, camera);
    let mut out = Made {
        cut: plain.cut,
        tips: plain.tips,
        strokes: Vec::new(),
        traces: Vec::new(),
    };
    piece.patch(&mut out.tips, &made.tips);
    let inside = |p: P2| piece.holds(p);
    let outside = |p: P2| !piece.holds(p);
    out.traces.extend(held(&made.traces, &inside));
    out.traces.extend(held(&plain.traces, &outside));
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

pub(super) fn cover(
    plain: Made,
    pieces: &[Piece],
    camera: &Camera,
    (bodies, fixed): (&[Body], &[bool]),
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
    let pieces: Vec<Piece> = pieces
        .iter()
        .zip(fixed_sets.iter().zip(&active_sets))
        .map(|(piece, (piece_fixed, active))| {
            let solid = |p: P2| solid_at(piece, camera, (bodies, active), p);
            let mut out = piece
                .refined(bodies, camera, &solid, scale)
                .edged(&plain.strokes);
            if let Some(plane) = out.plane {
                let ring_box = out.reach.or_else(|| Box2::around(out.ring.iter().copied()));
                out.masks = mask::silhouettes(bodies, piece_fixed, ring_box, plane, camera);
            }
            out
        })
        .collect();
    let joined = join::joined(pieces);
    let active_sets: Vec<&Vec<bool>> = joined
        .iter()
        .filter_map(|(index, _)| active_sets.get(*index))
        .collect();
    let (first, pieces): (Vec<usize>, Vec<Piece>) = joined.into_iter().unzip();
    let mut out = blend_with(&pieces, &|index, piece| {
        take(first.get(index).copied().unwrap_or(index), piece)
    });
    let bare = |p: P2| !pieces.iter().any(|piece| piece.holds(p));
    out.traces.extend(held(&plain.traces, &bare));
    for (known, plain) in out.tips.iter_mut().zip(&plain.tips) {
        let rest = part(plain, &bare);
        known.area += rest.area;
        known.spots.extend(rest.spots);
    }
    for stroke in &plain.strokes {
        let edge = stroke.ink == Ink::Outline;
        let shown = |piece: &Piece, p: P2| piece.holds(p) && !(edge && piece.rim(p));
        let free = |p: P2| !pieces.iter().any(|piece| shown(piece, p));
        let parts = clipped(&stroke.path, &free).into_iter();
        out.strokes.extend(parts.map(|path| Stroke {
            ink: stroke.ink,
            path,
        }));
    }
    for (piece, active) in pieces.iter().zip(&active_sets) {
        let solid =
            |p: P2| !mask::covers(&piece.masks, p) && solid_at(piece, camera, (bodies, active), p);
        for path in piece.break_paths() {
            let parts = clipped(&path, &solid).into_iter();
            out.strokes.extend(parts.map(|path| Stroke {
                ink: Ink::Thin,
                path,
            }));
        }
    }
    out
}

#[cfg(test)]
#[path = "open.test.rs"]
mod tests;
