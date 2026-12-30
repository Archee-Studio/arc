use std::f64::consts::{FRAC_PI_2, PI, TAU};

use arc_kernel::solid::{Body, Box3, Curve, Pose, V3};

pub(crate) use crate::ink::flat::{Ink, P2, Path2, Stroke};
pub(crate) use crate::layout::sheet::clipped;
use crate::project::part::thread::{ABOVE, SAME, Thread, bare, filled, free};
pub(crate) use crate::project::view::camera::Camera;
pub(crate) use crate::project::view::sight::{Plane, project};

const MOUTH_SPOTS: u32 = 8;
const RING_STEPS: u32 = 32;
const MAX_RINGS: f64 = 28.0;
const NEAR: f64 = 0.05;
const RUN_OUT: f64 = 1.732_050_807_568_877_2;

pub(crate) struct Look<'a> {
    pub(crate) bodies: &'a [Body],
    pub(crate) whole: &'a [bool],
    pub(crate) camera: Camera,
    pub(crate) plane: Option<Plane>,
    pub(crate) hidden: bool,
    pub(crate) bores: bool,
    pub(crate) rooms: &'a [String],
    boxes: Vec<Option<Box3>>,
}

impl<'a> Look<'a> {
    pub(crate) fn new(
        bodies: &'a [Body],
        whole: &'a [bool],
        camera: Camera,
        plane: Option<Plane>,
        (hidden, bores): (bool, bool),
        rooms: &'a [String],
    ) -> Self {
        Self {
            bodies,
            whole,
            camera,
            plane,
            hidden,
            bores,
            rooms,
            boxes: bodies.iter().map(Body::bounds).collect(),
        }
    }

    fn open(&self, p: V3) -> bool {
        let toward = self.camera.toward;
        let room = self
            .plane
            .map_or(f64::INFINITY, |plane| toward.dot(plane.at - p));
        let mut near = self.bodies.iter().zip(self.whole).zip(&self.boxes);
        !near.any(|((body, whole), around)| {
            let until = if *whole { f64::INFINITY } else { room };
            around.is_some_and(|around| around.hit(p, toward))
                && body
                    .spans(p, toward)
                    .iter()
                    .any(|(a, b)| b.min(until) - a.max(0.0) > 1e-5)
        })
    }

    fn put(&self, curve: &Curve, deep: f64, ink: Ink, out: &mut Vec<Stroke>) {
        let Camera { right, up, toward } = self.camera;
        let Some(path) = project(curve, &self.camera, 0.0, 1.0) else {
            return;
        };
        let spot = |p: P2| right * p.x + up * p.y + toward * deep;
        let seen = clipped(&path, &|p| self.open(spot(p)));
        out.extend(seen.into_iter().map(|path| Stroke { ink, path }));
        if self.hidden {
            let behind = clipped(&path, &|p| !self.open(spot(p)));
            out.extend(behind.into_iter().map(|path| Stroke {
                ink: Ink::Hidden,
                path,
            }));
        }
    }

    fn side(&self, thread: &Thread, pose: &Pose, out: &mut Vec<Stroke>) {
        let toward = self.camera.toward;
        let across = pose.x.cross(toward).unit();
        let level = toward.dot(pose.at);
        let deep = match self.plane {
            Some(plane) if thread.hole => {
                let off = toward.dot(plane.at) - level;
                if off.abs() > ABOVE {
                    return;
                }
                level + off
            }
            _ if thread.hole => level,
            _ => level + thread.major + ABOVE,
        };
        let flank = if thread.hole {
            deep
        } else {
            let rise = thread.major.mul_add(thread.major, -(thread.core * thread.core));
            level + rise.max(0.0).sqrt() + ABOVE
        };
        let thin = if thread.hole {
            thread.major
        } else {
            thread.core
        };
        let hole = thread.hole && self.plane.is_none();
        let ink = |ink: Ink| if hole { Ink::Hidden } else { ink };
        let in_room = self.rooms.is_empty() || crate::project::view::sight::listed(self.rooms, &thread.path);
        if hole && !self.hidden && !(self.bores && in_room) {
            return;
        }
        let cleared = if !thread.hole && self.plane.is_some() {
            let mut spans = Vec::new();
            let axis = pose.x.unit();
            for (body, whole) in self.bodies.iter().zip(self.whole) {
                if *whole {
                    continue;
                }
                for leaf in body.leaves.iter().filter(|leaf| leaf.cut && !leaf.fill) {
                    if !matches!(leaf.shape, arc_kernel::solid::Shape::Turn { .. }) {
                        continue;
                    }
                    let (lo, hi) = leaf.shape.outline().bounds();
                    if hi.1 <= thread.major + ABOVE {
                        continue;
                    }
                    let off = leaf.pose.at - pose.at;
                    if leaf.pose.x.unit().dot(axis).abs() < 1.0 - 1e-6
                        || (off - axis * off.dot(axis)).size() > ABOVE
                    {
                        continue;
                    }
                    let a = (leaf.pose.apply(V3::X * lo.0) - pose.at).dot(axis);
                    let b = (leaf.pose.apply(V3::X * hi.0) - pose.at).dot(axis);
                    spans.push((a.min(b), a.max(b)));
                }
            }
            spans.sort_by(|a, b| a.0.total_cmp(&b.0));
            spans
        } else {
            Vec::new()
        };
        let filled = if thread.hole {
            filled(self.bodies, thread, pose)
        } else {
            cleared
        };
        let beside = |r: f64| {
            let mut shut = filled.clone();
            if thread.hole && self.plane.is_some() {
                let from = pose.apply(V3::default()) + across * (r + r.signum() * ABOVE);
                shut.extend(bare(self.bodies, thread, from, pose.x));
                shut.sort_by(|a, b| a.0.total_cmp(&b.0));
            }
            shut
        };
        let (above, below) = (beside(thread.major), beside(-thread.major));
        let shut = |spans: &[(f64, f64)], x: f64| spans.iter().any(|(a, b)| *a < x && x < *b);
        for (index, (from, to)) in thread.spans.iter().enumerate() {
            let root = thread
                .root_spans
                .get(index)
                .copied()
                .unwrap_or((*from, *to));
            let at = |x: f64, r: f64| pose.apply(V3::X * x) + across * r;
            let mut line = |a: V3, b: V3, kind: Ink, deep: f64| {
                let curve = Curve::Line { a, b };
                if hole {
                    let path = project(&curve, &self.camera, 0.0, 1.0);
                    out.extend(path.map(|path| Stroke {
                        ink: ink(kind),
                        path,
                    }));
                } else {
                    self.put(&curve, deep, kind, out);
                }
            };
            for (r, shut) in [(thin, &above), (-thin, &below)] {
                for (a, b) in free(root, shut) {
                    line(at(a, r), at(b, r), Ink::Thin, flank);
                }
            }
            for x in [*from, *to] {
                let rim = x < thread.mouth.0 + SAME || x > thread.mouth.1 - SAME;
                if !rim && !(shut(&above, x) && shut(&below, x)) {
                    line(at(x, -thread.major), at(x, thread.major), Ink::Outline, deep);
                }
            }
            let run = RUN_OUT * (thread.major - thread.core);
            if !thread.hole && from - run > thread.mouth.0 + SAME {
                for side in [1.0, -1.0] {
                    let (a, b) = (side * thread.core, side * thread.major);
                    line(at(*from, a), at(from - run, b), Ink::Thin, flank);
                }
            }
        }
    }

    fn end(&self, thread: &Thread, pose: &Pose, out: &mut Vec<Stroke>) {
        let Camera { right, up, toward } = self.camera;
        let ahead = pose.x.dot(toward) > 0.0;
        let face = match (thread.hole, ahead) {
            (true, false) | (false, true) => {
                if thread.hole {
                    thread.mouth.0
                } else {
                    thread.whole
                }
            }
            (true, true) => thread.mouth.1,
            (false, false) => 0.0,
        };
        let threaded = thread
            .spans
            .iter()
            .any(|(from, to)| (from - face).abs() < SAME || (to - face).abs() < SAME);
        if !threaded {
            return;
        }
        let above = |plane: Plane| toward.dot(pose.apply(V3::X * face) - plane.at);
        let over = self.plane.map_or(0.0, above).max(0.0);
        let center = pose.apply(V3::X * face) - toward * over;
        if thread.hole && !self.mouth(thread, center) {
            return;
        }
        let r = if thread.hole {
            thread.major
        } else {
            thread.core
        };
        let (sin, cos) = (FRAC_PI_2 + 0.1).sin_cos();
        let curve = Curve::Arc {
            center,
            u: (right * cos + up * sin) * r,
            v: (up * cos - right * sin) * r,
            sweep: 0.75 * TAU,
        };
        self.put(&curve, toward.dot(center) + ABOVE, Ink::Thin, out);
    }

    fn mouth(&self, thread: &Thread, center: V3) -> bool {
        let Camera { right, up, toward } = self.camera;
        let below = center - toward * ABOVE;
        (0..MOUTH_SPOTS).any(|index| {
            let (sin, cos) = (TAU * f64::from(index) / f64::from(MOUTH_SPOTS)).sin_cos();
            let way = right * cos + up * sin;
            let held = |r: f64| self.bodies.iter().any(|body| body.contains(below + way * r));
            held(thread.major + ABOVE) && !held(thread.core - ABOVE)
        })
    }

    fn oblique(&self, thread: &Thread, pose: &Pose, out: &mut Vec<Stroke>) {
        let toward = self.camera.toward;
        let axis = pose.x.unit();
        let facing = (toward - axis * axis.dot(toward)).unit();
        let u = if thread.hole { -facing } else { facing };
        let v = axis.cross(u).unit();
        let r = if thread.hole {
            thread.minor
        } else {
            thread.major
        };
        let probe_r = if thread.hole { r - ABOVE } else { r + ABOVE };
        let filled = if thread.hole {
            filled(self.bodies, thread, pose)
        } else {
            Vec::new()
        };
        for span in &thread.ring_spans {
            for (from, to) in free(*span, &filled) {
                let len = to - from;
                if len <= SAME {
                    continue;
                }
                let step = thread.pitch.max(len / MAX_RINGS);
                let count = ((len / step) - 0.01).floor().max(1.0);
                let gap = len / (count + 1.0);
                let mut index = 1_u32;
                while f64::from(index) <= count {
                    let x = f64::from(index).mul_add(gap, from);
                    let center = pose.apply(V3::X * x);
                    let mut run = Vec::new();
                    for part in 0..=RING_STEPS {
                        let angle = PI * f64::from(part) / f64::from(RING_STEPS);
                        let normal = v * (-angle.cos()) + u * angle.sin();
                        let q = center + normal * r;
                        if self.open(center + normal * probe_r) {
                            run.push(self.camera.flat(q));
                        } else if run.len() >= 2 {
                            out.push(Stroke {
                                ink: Ink::Thin,
                                path: Path2::Poly(std::mem::take(&mut run)),
                            });
                        } else {
                            run.clear();
                        }
                    }
                    if run.len() >= 2 {
                        out.push(Stroke {
                            ink: Ink::Thin,
                            path: Path2::Poly(run),
                        });
                    }
                    index += 1;
                }
            }
        }
    }
}

fn ahead(thread: &Thread, pose: &Pose, plane: Plane) -> bool {
    let along = pose.x.dot(plane.toward);
    let reach = thread.major * (1.0 - along * along).max(0.0).sqrt();
    let off = plane.toward.dot(pose.at - plane.at);
    off.min(along.mul_add(thread.whole, off)) - reach > -SAME
}

pub(crate) fn far_tips(threads: &[Thread], camera: &Camera, plane: Plane) -> Vec<(P2, f64)> {
    let tip = |thread: &Thread, pose: &Pose| {
        let deep = camera.toward.dot(pose.apply(V3::X * thread.whole) - plane.at);
        let far = pose.x.dot(camera.toward) > 1.0 - 1e-9 && deep < -SAME;
        far.then(|| (camera.flat(pose.at), thread.major + ABOVE))
    };
    let screws = threads.iter().filter(|thread| !thread.hole);
    screws.flat_map(|thread| thread.poses.iter().filter_map(move |pose| tip(thread, pose))).collect()
}

pub(crate) fn gaps(
    threads: &[Thread],
    (camera, plane): (&Camera, Plane),
    wide: f64,
    strokes: &[Stroke],
) -> Vec<(P2, f64, f64)> {
    let depth = |p: V3| camera.toward.dot(p - plane.at);
    let gap = |thread: &Thread, pose: &Pose| {
        let ends = [depth(pose.at), depth(pose.apply(V3::X * thread.whole))];
        let crossed = ends[0].min(ends[1]) < -SAME && ends[0].max(ends[1]) > SAME;
        if !crossed || pose.x.dot(camera.toward).abs() < 1.0 - 1e-9 {
            return None;
        }
        let center = camera.flat(pose.at);
        let rims = strokes.iter().filter_map(|stroke| match stroke.path {
            Path2::Arc { center: at, radius, .. } if at.to(center) < SAME => Some(radius),
            _ => None,
        });
        let rim = rims.filter(|r| *r < thread.major + wide).fold(thread.major, f64::max);
        (rim > thread.major + SAME).then_some((center, thread.major, rim))
    };
    let screws = threads.iter().filter(|thread| !thread.hole);
    screws.flat_map(|thread| thread.poses.iter().filter_map(|pose| gap(thread, pose)).collect::<Vec<_>>()).collect()
}

pub(crate) fn spot_in_gap(spot: P2, (center, shank, rim): (P2, f64, f64)) -> bool {
    let r = center.to(spot);
    r > shank + SAME && r < rim - SAME
}

pub(crate) fn in_gap(path: &Path2, (center, shank, rim): (P2, f64, f64)) -> bool {
    let spots = [0.0, 0.25, 0.5, 0.75, 1.0].map(|t| center.to(path.at(t)));
    let within = spots.iter().all(|r| *r > shank + SAME && *r < rim + NEAR);
    within && spots.iter().any(|r| *r < rim - NEAR)
}

pub(crate) fn seen(threads: &[Thread], look: &Look<'_>, strokes: &mut Vec<Stroke>) {
    for thread in threads {
        for pose in &thread.poses {
            if look.plane.is_some_and(|plane| ahead(thread, pose, plane)) {
                continue;
            }
            let along = pose.x.dot(look.camera.toward).abs();
            if along < 1e-9 {
                look.side(thread, pose, strokes);
            } else if along > 1.0 - 1e-9 {
                let center = look.camera.flat(pose.at);
                strokes.retain(|stroke| {
                    !matches!(stroke.path, Path2::Arc { center: at, radius, .. }
                        if !thread.hole && at.to(center) < SAME && (radius - thread.minor).abs() < SAME)
                });
                look.end(thread, pose, strokes);
            } else {
                look.oblique(thread, pose, strokes);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::f64::consts::TAU;

    use arc_kernel::solid::{Body, Leaf, Outline, Pose, Shape, V3};

    use super::{Camera, Ink, Look, Plane, Thread, seen};

    #[test]
    fn assembly_side_view_skips_unlisted_hidden_tapped_hole_stubs() -> Result<(), String> {
        let cyl = |r: f64, len: f64| Shape::Turn {
            outline: Outline::polygon(&[(0.0, 0.0), (len, 0.0), (len, r), (0.0, r)]),
            sweep: TAU,
        };
        let pose = Pose::new(V3::default(), V3::Y, V3::X);
        let housing = Body {
            path: "asm.base".to_owned(),
            leaves: vec![
                Leaf::new("asm.base.boss", cyl(20.0, 25.0), pose),
                Leaf::new("asm.base.back_one.bore", cyl(4.0, 20.0), pose).hole(),
            ],
        };
        let bolt = Body {
            path: "asm.cover.screws".to_owned(),
            leaves: vec![Leaf::new("asm.cover.screws.shank", cyl(4.0, 12.0), pose)],
        };
        let thread = Thread {
            path: "asm.base.back_one.bore".to_owned(),
            label: "M8".to_owned(),
            hole: true,
            length: 16.0,
            whole: 20.0,
            mouth: (0.0, 20.0),
            poses: vec![pose],
            major: 4.0,
            minor: 3.3,
            core: 3.3,
            pitch: 1.25,
            spans: vec![(0.0, 16.0)],
            root_spans: vec![(0.0, 16.0)],
            ring_spans: vec![(0.0, 16.0)],
            tip: true,
        };
        let bodies = [housing, bolt];
        let camera = Camera::named("left").ok_or_else(|| "missing left camera".to_owned())?;
        let rooms = vec!["asm.base.room".to_owned()];

        let mut assembly_strokes = Vec::new();
        let assembly_look = Look::new(&bodies, &[false, true], camera, None, (false, true), &rooms);
        seen(
            std::slice::from_ref(&thread),
            &assembly_look,
            &mut assembly_strokes,
        );
        if !assembly_strokes.is_empty() {
            return Err("expected unlisted hidden tapped hole to be skipped".to_owned());
        }

        let mut single_strokes = Vec::new();
        let single_look = Look::new(&bodies, &[false, true], camera, None, (false, true), &[]);
        seen(
            std::slice::from_ref(&thread),
            &single_look,
            &mut single_strokes,
        );
        if single_strokes.is_empty() || !single_strokes.iter().all(|s| s.ink == Ink::Hidden) {
            return Err("expected single-part tapped hole to emit hidden lines".to_owned());
        }

        let cut = Plane {
            at: V3::default(),
            toward: camera.toward,
        };
        let mut local_strokes = Vec::new();
        let local_look = Look::new(
            &bodies,
            &[false, true],
            camera,
            Some(cut),
            (false, false),
            &rooms,
        );
        seen(
            std::slice::from_ref(&thread),
            &local_look,
            &mut local_strokes,
        );
        if !local_strokes.iter().any(|s| s.ink == Ink::Thin) {
            return Err("expected cut view tapped hole to emit thin thread lines".to_owned());
        }
        Ok(())
    }
}
