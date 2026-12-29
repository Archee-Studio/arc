use std::f64::consts::{FRAC_PI_2, PI, TAU};

use arc_kernel::solid::{Body, Box3, Curve, Pose, V3};

pub(crate) use crate::ink::flat::{Ink, P2, Path2, Stroke};
pub(crate) use crate::layout::sheet::clipped;
use crate::project::part::thread::{ABOVE, SAME, Thread, filled, free};
pub(crate) use crate::project::view::camera::Camera;
pub(crate) use crate::project::view::sight::{Plane, project};

const RING_STEPS: u32 = 32;
const MAX_RINGS: f64 = 28.0;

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
        let thin = if thread.hole {
            thread.major
        } else {
            thread.minor
        };
        let hole = thread.hole && self.plane.is_none();
        let ink = |ink: Ink| if hole { Ink::Hidden } else { ink };
        let in_room = self.rooms.is_empty() || crate::project::view::sight::listed(self.rooms, &thread.path);
        if hole && !self.hidden && !(self.bores && in_room) {
            return;
        }
        let filled = if thread.hole {
            filled(self.bodies, thread, pose)
        } else {
            Vec::new()
        };
        for (index, (from, to)) in thread.spans.iter().enumerate() {
            let root = thread
                .root_spans
                .get(index)
                .copied()
                .unwrap_or((*from, *to));
            let at = |x: f64, r: f64| pose.apply(V3::X * x) + across * r;
            let mut line = |a: V3, b: V3, kind: Ink| {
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
            for r in [thin, -thin] {
                for (a, b) in free(root, &filled) {
                    line(at(a, r), at(b, r), Ink::Thin);
                }
            }
            for x in [*from, *to] {
                let rim = x < thread.mouth.0 + SAME || x > thread.mouth.1 - SAME;
                if !rim && !filled.iter().any(|(a, b)| *a < x && x < *b) {
                    let end_ink = if thread.hole { Ink::Outline } else { Ink::Thin };
                    line(at(x, -thread.major), at(x, thread.major), end_ink);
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
        let center = pose.apply(V3::X * face);
        let r = if thread.hole {
            thread.major
        } else {
            thread.minor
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
