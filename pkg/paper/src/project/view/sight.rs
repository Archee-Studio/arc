mod face;
mod line;
mod middle;
mod mouth;
pub(crate) mod poly;
mod rim;
mod ring;
mod soft;

use std::sync::Arc;

use arc_kernel::solid::{Body, Box3, Curve, FeatureKind, Last, Leaf, Near, Shade, Shape, V3, slice};

pub(crate) use crate::ink::flat::{Box2, Ink, P2, Path2, Stroke};
use super::camera::Camera;
use super::keep::{bare, halves, seated};
use super::share::{share, share_lpt};
use super::teeth::Teeth;

use self::line::{Kind, Line, curves, melted, straight};
use self::middle::middle;
use self::mouth::{fillet_wall, mouth};
pub(crate) use self::soft::castings;
use self::ring::{LOOSE, NEAR as RING_NEAR, PEEKS, RING, hoop_near, ring_near, smooth_near};

const CLOSE: f64 = 4e-5;
const SPECK: f64 = 0.04;
const PEEK: f64 = 0.01;
const SKIN: f64 = 1e-5;
const SIDE: f64 = 2e-3;
const BEND: f64 = 0.04;
const NOTCH: f64 = 0.15;
const NOTCH_DEEP: [f64; 6] = [0.0, 0.4, 0.8, 1.2, 1.6, 2.0];
const SHALLOW: f64 = 5e-3;
const BEHIND: f64 = 0.6;
const TOUCH: V3 = V3::new(PEEK, PEEK, PEEK);

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Plane {
    pub(crate) at: V3,
    pub(crate) toward: V3,
}

impl Plane {
    pub(crate) fn back(self) -> Self {
        Self {
            toward: -self.toward,
            ..self
        }
    }

    pub(crate) fn holds(&self, bounds: &Box3) -> bool {
        !self.clears(bounds) && !self.back().clears(bounds)
    }

    pub(crate) fn clears(&self, bounds: &Box3) -> bool {
        bounds
            .corners()
            .iter()
            .all(|p| self.toward.dot(*p - self.at) > -1e-6)
    }
}

pub(crate) type Trace = (Arc<str>, Path2);

#[derive(Debug, Default)]
pub(crate) struct Seen {
    pub(crate) traces: Vec<Trace>,
    pub(crate) strokes: Vec<Stroke>,
    pub(crate) cut: Vec<(usize, Vec<Path2>)>,
    pub(crate) tips: Vec<Glimpse>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Glimpse {
    pub(crate) spots: Vec<P2>,
    pub(crate) area: f64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Nothing,
    Hidden,
    Meshed,
    Visible,
}

struct Eye<'a> {
    body: &'a Body,
    shade: &'a Shade<'a>,
    last: Last,
    hidden: bool,
    bores: bool,
    cast: bool,
    soft: bool,
    section: bool,
    leaning: Vec<Box3>,
    toes: Vec<Box3>,
    toward: V3,
    teeth: &'a Teeth<'a>,
}

fn leaning(body: &Body) -> Vec<Box3> {
    let melts = |leaf: &Leaf| leaf.fill && leaf.kind == FeatureKind::Round;
    if !body.leaves.iter().any(melts) {
        return Vec::new();
    }
    let drafted = |leaf: &&Leaf| leaf.trims.iter().any(|trim| trim.kind == FeatureKind::Draft);
    let solid = body.leaves.iter().filter(|leaf| !leaf.cut);
    solid.filter(drafted).map(|leaf| leaf.bounds).collect()
}

fn toes(body: &Body, toward: V3) -> Vec<Box3> {
    let heels = body.leaves.iter().filter(|leaf| melted(leaf));
    let above = heels.filter(|leaf| leaf.pose.x.cross(leaf.pose.y).dot(toward).abs() > 0.5);
    above.map(|leaf| leaf.bounds).collect()
}

impl Eye<'_> {
    fn leans(&self, p: V3) -> bool {
        self.leaning.iter().any(|area| area.holds(p, RING_NEAR))
    }

    fn open(&self, p: V3, tangent: V3, beside: Option<&str>) -> bool {
        let n = tangent.normal();
        let a = n * PEEK;
        let b = tangent.cross(n) * PEEK;
        PEEKS.as_chunks::<4>().0.iter().any(|&[s0, s1, s2, s3]| {
            let pts = [
                p + a * s0.1.1 + b * s0.1.0,
                p + a * s1.1.1 + b * s1.1.0,
                p + a * s2.1.1 + b * s2.1.0,
                p + a * s3.1.1 + b * s3.1.0,
            ];
            self.shade.any_open4(pts, beside, &self.last)
        })
    }

    fn touches(&self, index: usize, p: V3) -> bool {
        self.body.leaves.get(index).is_none_or(|leaf| {
            let mut spots = Box3 { low: p - TOUCH, high: p + TOUCH }.corners().into_iter();
            leaf.trims.is_empty() || leaf.contains(p) || spots.any(|spot| leaf.contains(spot))
        })
    }

    fn state(&self, line: &Line, near: &Near<'_>, t: f64) -> State {
        let Line {
            curve,
            outline,
            kind,
            owners,
            ..
        } = line;
        let fine = *kind == Kind::Fine;
        let (p, tangent) = (curve.at(t), curve.tangent(t));
        if *kind == Kind::Runout {
            let far = V3::new(BEHIND, BEHIND, BEHIND);
            let around = Box3 { low: p - far, high: p + far };
            let held = around.corners().iter().any(|p| near.contains(*p));
            return match (held, self.open(p, tangent, None)) {
                (false, _) => State::Nothing,
                (true, true) => State::Visible,
                (true, false) if self.hidden => State::Hidden,
                _ => State::Nothing,
            };
        }
        if line.ends_before(p) {
            return State::Nothing;
        }
        if !outline && self.toes.iter().any(|toe| toe.holds(p, RING_NEAR)) {
            return State::Nothing;
        }
        if owners.iter().flatten().any(|index| !self.touches(*index, p)) {
            return State::Nothing;
        }
        let traced = matches!(curve, Curve::Trace(_));
        let bend = match (fine, traced) {
            (true, _) => SHALLOW,
            (_, true) => LOOSE,
            _ if self.leans(p) => LOOSE,
            _ => BEND,
        };
        let ring = ring_near(near, p, tangent, bend);
        if ring.inside == 0 || ring.inside == RING || (ring.smooth && !outline) {
            return State::Nothing;
        }
        if self.cast && !outline && !traced {
            let ring = hoop_near(near, (p, CLOSE), tangent, bend);
            if ring.inside == 0 || ring.inside == RING || ring.smooth {
                return State::Nothing;
            }
        }
        if !outline && traced && !fine {
            let t = curve.exact(t);
            if smooth_near(near, curve.at(t), curve.tangent(t)) {
                return State::Nothing;
            }
        }
        if self.soft && !outline && soft::crossed(self.body, *owners, p) {
            let side = tangent.cross(self.toward).unit();
            if !soft::contour(self.body, p, side, self.toward) {
                return State::Nothing;
            }
        }
        let mesh = (*kind == Kind::Tooth)
            .then(|| self.teeth.mesh(&self.body.path, p))
            .flatten();
        if let Some(mesh) = mesh {
            if self.open(p, tangent, Some(mesh.other)) {
                if mesh.behind {
                    State::Meshed
                } else {
                    State::Visible
                }
            } else if self.hidden || (self.bores && *kind == Kind::Bore) {
                State::Hidden
            } else {
                State::Nothing
            }
        } else if self.open(p, tangent, None) {
            State::Visible
        } else if self.hidden || (self.bores && *kind == Kind::Bore) {
            State::Hidden
        } else {
            State::Nothing
        }
    }

    fn bridge(&self, line: &Line, near: &Near<'_>, runs: &mut Vec<(f64, f64, State)>) {
        let side = line.curve.tangent(0.5).cross(self.toward).unit();
        let held = |t: f64| {
            let (p, tangent) = (line.curve.at(t), line.curve.tangent(t));
            let air = ring_near(near, p, tangent, BEND).inside == 0;
            air && self.open(p, tangent, None) && [-NOTCH, NOTCH].iter().any(|shift| {
                let deep = |far: &f64| near.contains(p + side * *shift + self.toward * *far);
                NOTCH_DEEP.iter().any(|far| deep(far) || deep(&-far))
            })
        };
        let mut index = 1;
        while index + 1 < runs.len() {
            let (Some(before), Some(gap), Some(after)) =
                (runs.get(index - 1).copied(), runs.get(index).copied(), runs.get(index + 1).copied())
            else {
                return;
            };
            let spots = [0.02, 0.25, 0.5, 0.75, 0.98];
            let small = gap.2 == State::Nothing
                && (before.2, after.2) == (State::Visible, State::Visible)
                && spots.iter().all(|t| held(gap.0 + (gap.1 - gap.0) * t));
            if small {
                runs.splice(index - 1..=index + 1, [(before.0, after.1, State::Visible)]);
            } else {
                index += 1;
            }
        }
    }

    fn runs(&self, line: &Line) -> Vec<(f64, f64, State)> {
        let area = line.curve.bounds().map_or(
            Box3 {
                low: V3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY),
                high: V3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY),
            },
            |mut area| {
                let pad = V3::new(RING_NEAR * 4.0, RING_NEAR * 4.0, RING_NEAR * 4.0);
                area.low = area.low - pad;
                area.high = area.high + pad;
                area
            },
        );
        let near = self.body.near_box(area);
        let mut steps = if line.kind == Kind::Fine { 480 } else { 24 };
        while steps < 240 && f64::from(steps) < line.curve.length() {
            steps += 24;
        }
        let place = |index: i32| (f64::from(index) + 0.5) / f64::from(steps);
        let mouth = mouth(self.body, line, self.toward);
        let state = |t: f64| match &mouth {
            Some(mouth) if mouth.in_floor(line.curve.at(t)) => State::Nothing,
            _ if self.section && fillet_wall(self.body, line.curve.at(t), self.toward) => State::Nothing,
            _ => self.state(line, &near, t),
        };
        let mut out = Vec::new();
        let mut start = 0.0;
        let mut now = state(place(0));
        for index in 1..steps {
            let next = state(place(index));
            if next == now {
                continue;
            }
            let (mut low, mut high) = (place(index - 1), place(index));
            for _ in 0..26 {
                let middle = f64::midpoint(low, high);
                if state(middle) == now {
                    low = middle;
                } else {
                    high = middle;
                }
            }
            out.push((start, low, now));
            start = high;
            now = next;
        }
        out.push((start, 1.0, now));
        if line.outline && matches!(line.curve, Curve::Line { .. }) {
            self.bridge(line, &near, &mut out);
        }
        let speck = if self.cast {
            SPECK / line.curve.length().max(SPECK)
        } else {
            1e-7
        };
        out.retain(|(a, b, state)| *state != State::Nothing && b - a > speck);
        out
    }
}

pub(crate) fn project(curve: &Curve, camera: &Camera, from: f64, to: f64) -> Option<Path2> {
    if let Curve::Line { .. } = curve {
        let (a, b) = (camera.flat(curve.at(from)), camera.flat(curve.at(to)));
        return (a.to(b) > 1e-4).then_some(Path2::Line(a, b));
    }
    if let Curve::Arc {
        center,
        u,
        v,
        sweep,
    } = curve
    {
        let normal = u.cross(*v).unit();
        let even = u.dot(*v).abs() < 1e-9 && (u.size() - v.size()).abs() < 1e-9;
        if even && normal.dot(camera.toward).abs() > 1.0 - 1e-9 {
            let middle = camera.flat(*center);
            let start = camera.flat(curve.at(from));
            let sign = normal.dot(camera.toward).signum();
            let path = Path2::Arc {
                center: middle,
                radius: u.size(),
                from: (start.y - middle.y).atan2(start.x - middle.x),
                sweep: sign * sweep * (to - from),
            };
            return (path.length() > 1e-4).then_some(path);
        }
    }
    let points: Vec<P2> = curve
        .stops(from, to)
        .into_iter()
        .map(|t| camera.flat(curve.at(t)))
        .collect();
    let reach = points
        .iter()
        .filter_map(|p| points.first().map(|first| first.to(*p)))
        .fold(0.0, f64::max);
    if reach < 1e-4 {
        return None;
    }
    straight(&points).or(Some(Path2::Poly(points)))
}

pub(crate) struct Scene<'a> {
    pub(crate) bodies: &'a [Body],
    pub(crate) whole: &'a [bool],
    pub(crate) ahead: &'a [bool],
    pub(crate) camera: Camera,
    pub(crate) plane: Option<Plane>,
    pub(crate) hidden: bool,
    pub(crate) bores: bool,
    pub(crate) only_cut: bool,
    pub(crate) plain: &'a [String],
    pub(crate) rooms: &'a [String],
    pub(crate) ribs: &'a [String],
    pub(crate) cast: &'a [String],
    pub(crate) mend: bool,
}

fn draw(
    scene: &Scene<'_>,
    shade: &Shade<'_>,
    (body, cut): (&Body, bool),
    line: &Line,
    teeth: &Teeth<'_>,
) -> (Vec<Stroke>, Vec<Path2>) {
    let mut strokes = Vec::new();
    let mut faces = Vec::new();
    let curve = &line.curve;
    let on_plane = cut
        && scene.plane.is_some_and(|plane| {
            [0.0, 0.31, 0.5, 0.77, 1.0]
                .iter()
                .all(|t| plane.toward.dot(curve.at(*t) - plane.at).abs() < 1e-4)
        });
    if scene.only_cut && cut && !on_plane && line.kind != Kind::Bore {
        return (strokes, faces);
    }
    let eye = Eye {
        body,
        shade,
        last: Last::default(),
        hidden: scene.hidden,
        bores: scene.bores,
        leaning: leaning(body),
        toes: toes(body, scene.camera.toward),
        toward: scene.camera.toward,
        cast: body.leaves.iter().any(|leaf| leaf.fill || !leaf.trims.is_empty()),
        soft: !on_plane && scene.cast.contains(&body.path),
        section: scene.plane.is_some() && !on_plane,
        teeth,
    };
    let line = Line {
        curve: curve.clone(),
        outline: line.outline && !on_plane,
        kind: line.kind,
        owners: line.owners,
        tails: line.tails.clone(),
        caps: line.caps.clone(),
    };
    let uncut = scene.plane.is_none();
    for (from, to, state) in eye.runs(&line) {
        let Some(path) = project(curve, &scene.camera, from, to) else {
            continue;
        };
        if on_plane && state != State::Meshed {
            faces.push(path);
        } else if state != State::Meshed || (path.length() >= COVERED && (on_plane || uncut)) {
            let ink = if state == State::Visible { Ink::Outline } else { Ink::Hidden };
            strokes.push(Stroke { ink, path });
        }
    }
    (strokes, faces)
}

const COVERED: f64 = 1.2;
const GRID: u16 = 24;
const SPOTS: usize = 24;
const REACH: usize = 2;

pub(crate) fn glimpse(index: usize, body: &Body, shade: &Shade<'_>, camera: &Camera) -> Glimpse {
    let Some(bounds) = body.bounds() else {
        return Glimpse::default();
    };
    let far = camera.toward * 1e6;
    let front = |flat: P2| {
        let p = camera.right * flat.x + camera.up * flat.y;
        let from = p + camera.toward * camera.toward.dot(bounds.middle()) + far;
        shade.front(index, from)
    };
    let Some(flat) = Box2::around(bounds.corners().map(|p| camera.flat(p))) else {
        return Glimpse::default();
    };
    let spot = |index: usize| {
        let place = |index: usize| {
            let step = u32::try_from(index).map_or(0.0, f64::from);
            (step + 0.5) / f64::from(GRID)
        };
        P2::new(
            flat.low.mix(flat.high, place(index % usize::from(GRID))).x,
            flat.low.mix(flat.high, place(index / usize::from(GRID))).y,
        )
    };
    let wide = usize::from(GRID);
    let open: Vec<bool> = (0..wide * wide).map(|index| front(spot(index))).collect();
    let held = |index: usize| open.get(index).copied().unwrap_or(false);
    let inner = |index: usize| {
        let (x, y) = (index % wide, index / wide);
        let inside = x > 0 && y > 0 && x + 1 < wide && y + 1 < wide;
        inside && held(index - 1) && held(index + 1) && held(index - wide) && held(index + wide)
    };
    let seen: Vec<usize> = (0..wide * wide).filter(|index| held(*index)).collect();
    let mut near_deep = vec![false; wide * wide];
    for &index in &seen {
        if inner(index) {
            let (cx, cy) = (index % wide, index / wide);
            let y0 = cy.saturating_sub(REACH);
            let y1 = (cy + REACH).min(wide - 1);
            let x0 = cx.saturating_sub(REACH);
            let x1 = (cx + REACH).min(wide - 1);
            for y in y0..=y1 {
                for x in x0..=x1 {
                    if let Some(slot) = near_deep.get_mut(y * wide + x) {
                        *slot = true;
                    }
                }
            }
        }
    }
    let kept: Vec<usize> = seen
        .iter()
        .copied()
        .filter(|&index| inner(index) || !near_deep.get(index).copied().unwrap_or(false))
        .collect();
    let cell = (
        (flat.high.x - flat.low.x) / f64::from(GRID),
        (flat.high.y - flat.low.y) / f64::from(GRID),
    );
    let calm = kept.iter().copied();
    let calm: Vec<usize> = calm.filter(|index| middle(&open, wide, cell, *index)).collect();
    let kept = if calm.is_empty() { kept } else { calm };
    let share = seen.iter().fold(0.0, |sum, _| sum + 1.0) / f64::from(GRID).powi(2);
    Glimpse {
        spots: kept
            .iter()
            .step_by(kept.len().div_ceil(SPOTS).max(1))
            .map(|index| spot(*index))
            .collect(),
        area: share * (flat.high.x - flat.low.x) * (flat.high.y - flat.low.y),
    }
}

pub(crate) fn listed(rooms: &[String], path: &str) -> bool {
    rooms.iter().any(|room| {
        path.strip_prefix(room.as_str())
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(['.', '#']))
    })
}

pub(crate) fn see(scene: &Scene<'_>) -> Seen {
    let teeth = Teeth::new(scene.bodies, scene.plain, scene.camera.toward);
    let mut all = Vec::new();
    let mut cuts = Vec::new();
    for (index, (body, whole)) in scene.bodies.iter().zip(scene.whole).enumerate() {
        let ahead = scene.ahead.get(index) == Some(&true);
        let half = scene
            .plane
            .filter(|_| !whole)
            .and_then(|plane| halves(body, &plane));
        cuts.push(half.is_some());
        let front = |plane: Plane| body.bounds().is_some_and(|bounds| plane.clears(&bounds));
        let behind = |plane: Plane| {
            body.bounds()
                .is_some_and(|bounds| plane.back().clears(&bounds))
        };
        let gone = |plane: Plane| {
            let missed = front(plane) || (scene.only_cut && behind(plane));
            missed && !ahead && !(*whole && seated(scene, body, &plane))
        };
        if half.is_none() && ((scene.only_cut && !whole) || scene.plane.is_some_and(gone)) {
            all.push(Body {
                path: body.path.clone(),
                leaves: Vec::new(),
            });
            continue;
        }
        all.push(half.unwrap_or_else(|| body.clone()));
    }
    let plain = |path: &String| scene.plain.contains(path) || scene.ribs.contains(path);
    let skins = bare(&mut all, &cuts, &plain);
    let hatched = all.len();
    cuts.extend(skins.iter().map(|_| true));
    all.extend(skins);
    let shade = Shade::new(&all, scene.camera.toward);
    let named: Vec<(usize, &Body)> = all.iter().enumerate().collect();
    let tips = share_lpt(
        &named,
        |(_, body)| body.leaves.len(),
        |(index, body)| glimpse(*index, body, &shade, &scene.camera),
    );
    let all_shells: Vec<Vec<Vec<Leaf>>> = all
        .iter()
        .map(|body| {
            body.leaves
                .iter()
                .map(|leaf| leaf.shells().collect())
                .collect()
        })
        .collect();
    let leaves: Vec<(usize, usize)> = all
        .iter()
        .enumerate()
        .flat_map(|(index, body)| (0..body.leaves.len()).map(move |leaf| (index, leaf)))
        .collect();
    let found = share_lpt(
        &leaves,
        |(index, _)| all.get(*index).map_or(0, |body| body.leaves.len()),
        |(index, leaf)| {
            let Some(body) = all.get(*index) else {
                return Vec::new();
            };
            let own = body.leaves.get(*leaf);
            let in_room = own.is_some_and(|leaf| listed(scene.rooms, &leaf.path));
            let tooth = own.is_some_and(|leaf| teeth.owns(&leaf.path));
            let bore = own.is_some_and(|leaf| {
                let round = leaf.cut && matches!(leaf.shape, Shape::Turn { .. });
                (scene.rooms.is_empty() && round) || in_room
            });
            let edge = own.filter(|leaf| in_room && !leaf.cut);
            let kind = match (tooth, bore && edge.is_none()) {
                (true, _) => Kind::Tooth,
                (false, true) => Kind::Bore,
                (false, false) => Kind::Plain,
            };
            let cut = cuts.get(*index).is_some_and(|cut| *cut);
            let only = scene.plane.as_ref().filter(|_| scene.only_cut && cut);
            let body_shells = all_shells.get(*index).map_or(&[][..], Vec::as_slice);
            let (mut found, side_count) =
                curves(body, body_shells, *leaf, scene.camera.toward, only);
            if let Some(leaf) = own {
                found.retain(|line| !teeth.bare_wheel(&body.path, leaf, &line.curve));
            }
            let whole = if in_room { side_count } else { found.len() };
            for line in found.iter_mut().take(whole).filter(|line| line.kind != Kind::Runout) {
                line.kind = kind;
            }
            let named = body.leaves.iter().filter(|leaf| !leaf.cut && listed(scene.rooms, &leaf.path));
            for leaf in named {
                let plain = found.iter_mut().filter(|line| line.kind == Kind::Plain);
                for line in plain.filter(|line| rim::rim((body, leaf), &line.curve, scene.camera.toward)) {
                    line.kind = Kind::Bore;
                }
            }
            found
        },
    );
    let lines: Vec<(usize, Line)> = leaves
        .iter()
        .zip(found)
        .flat_map(|((index, _), lines)| lines.into_iter().map(move |line| (*index, line)))
        .collect();
    let jobs: Vec<(&Body, bool)> = all.iter().zip(cuts).collect();
    let drawn = share_lpt(
        &lines,
        |(index, line)| {
            let leaves = jobs.get(*index).map_or(0, |(body, _)| body.leaves.len());
            let fine = usize::from(line.kind == Kind::Fine) * 64;
            leaves + fine
        },
        |(index, line)| {
            jobs.get(*index)
                .map(|job| draw(scene, &shade, *job, line, &teeth))
                .unwrap_or_default()
        },
    );
    let mut seen = Seen {
        tips,
        ..Seen::default()
    };
    let names: Vec<Arc<str>> = all.iter().map(|body| body.path.as_str().into()).collect();
    let mut cut: Vec<Vec<Path2>> = vec![Vec::new(); all.len()];
    let mut over = Vec::new();
    for ((index, _), (strokes, faces)) in lines.iter().zip(drawn) {
        if jobs.get(*index).is_some_and(|job| !job.1) {
            over.extend(strokes.iter().map(|stroke| stroke.path.clone()));
        }
        if let Some(name) = names.get(*index) {
            let paths = strokes.iter().map(|stroke| stroke.path.clone());
            seen.traces
                .extend(paths.map(|path| (Arc::clone(name), path)));
        }
        seen.strokes.extend(strokes);
        if let Some(known) = cut.get_mut(*index) {
            known.extend(faces);
        }
    }
    if let Some(plane) = scene.plane {
        for (index, ((body, faces), job)) in all.iter().zip(&mut cut).zip(&jobs).enumerate() {
            if !job.1 {
                continue;
            }
            let skin = index >= hatched;
            if !skin && !crate::project::view::section::closed(faces) {
                let leaves = body.leaves.iter().filter(|leaf| !leaf.path.is_empty());
                let lines: Vec<Line> = leaves
                    .flat_map(|leaf| std::iter::once(leaf.clone()).chain(leaf.shells()))
                    .flat_map(|leaf| slice(&leaf, plane.at, plane.toward))
                    .map(|curve| Line {
                        curve,
                        outline: false,
                        kind: Kind::Fine,
                        owners: [None; 2],
                        tails: Vec::new(),
                        caps: Vec::new(),
                    })
                    .collect();
                for (_, found) in share(&lines, |line| draw(scene, &shade, *job, line, &teeth)) {
                    faces.extend(found);
                }
            }
            let Camera { right, up, toward } = scene.camera;
            let kept = |path: &Path2| {
                let at = path.at(0.5);
                let side = path.at(0.49).way(path.at(0.51)).left();
                let solid = |sign: f64| {
                    let p = at.along(side, sign * SIDE);
                    let world = right * p.x + up * p.y + toward * (toward.dot(plane.at) - SKIN);
                    body.contains(world)
                };
                solid(1.0) != solid(-1.0)
            };
            let tidy = crate::project::view::section::tidy(faces, &seen.strokes, scene.mend).into_iter();
            seen.strokes
                .extend(tidy.filter(|path| kept(path)).map(|path| Stroke {
                    ink: Ink::Outline,
                    path,
                }));
            if skin || crate::project::view::section::closed(faces) {
                continue;
            }
            face::mend(scene, (&shade, body, plane), &over, (faces, &mut seen.strokes));
        }
    }
    cut.truncate(hatched);
    if let Some(plane) = scene.plane {
        for (faces, body) in cut.iter_mut().zip(scene.bodies) {
            crate::project::view::keep::parted(faces, body, &scene.camera, plane);
        }
    }
    let cut = cut.into_iter().enumerate();
    seen.cut = cut.filter(|(_, faces)| !faces.is_empty()).collect();
    seen
}
