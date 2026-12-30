use std::f64::consts::FRAC_PI_2;

use arc_kernel::solid::{FeatureKind, Outline, Pose, Shape, Trim, V3};

use super::face::Rim;

const NEAR: f64 = 1e-3;
pub(super) const SEAM: f64 = 0.02;

#[derive(Clone, Debug, Default)]
pub(super) struct Lap {
    pub(super) own: Vec<Rim>,
    pub(super) host: Vec<Rim>,
    pub(super) brim: Vec<Rim>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Clip {
    at: V3,
    out: V3,
    edge: bool,
}

impl Clip {
    pub(super) const fn face(at: V3, out: V3) -> Self {
        Self {
            at,
            out,
            edge: false,
        }
    }

    fn past(&self, p: V3) -> f64 {
        (p - self.at).dot(self.out)
    }

    pub(super) fn cuts(&self, p: V3) -> bool {
        self.past(p) > NEAR
    }

    fn crossed(&self, from: V3, to: V3) -> Option<f64> {
        let (near, far) = (self.past(from), self.past(to));
        (near < NEAR && far > -NEAR && far > near).then_some(-near / (far - near))
    }

    pub(super) fn trim(&self, seat: &Pose, size: f64) -> Trim {
        let near = seat.at - self.out * self.past(seat.at);
        let face = Pose::new(near, self.out, self.out.normal());
        Trim {
            shape: Shape::Extrude {
                outline: Outline::polygon(&[
                    (-size, -size),
                    (size, -size),
                    (size, size),
                    (-size, size),
                ]),
                length: size,
            },
            pose: seat.inverse().then(&face),
            kind: if self.edge {
                FeatureKind::Blend
            } else {
                FeatureKind::Round
            },
        }
    }
}

pub(super) fn dies(clips: &[Clip], p: V3) -> bool {
    clips
        .iter()
        .any(|clip| clip.edge && clip.past(p).abs() < 2.0 * NEAR)
}

pub(super) fn beyond(clips: &[Clip], p: V3) -> bool {
    clips.iter().any(|clip| clip.past(p) > -NEAR)
}

fn nearest(all: impl Iterator<Item = Clip>, (from, to): (V3, V3)) -> Option<Clip> {
    all.filter_map(|clip| clip.crossed(from, to).map(|t| (t, clip)))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, clip)| clip)
}

impl Lap {
    fn beside(&self, p: V3) -> impl Iterator<Item = f64> {
        self.brim.iter().filter_map(move |rim| {
            let (a, b) = (rim.at(0.0), rim.at(1.0));
            let along = (p - a).dot((b - a).unit());
            let within = (0.0..=(b - a).size()).contains(&along);
            within.then(|| (p - a).dot(rim.out(0.5)))
        })
    }

    pub(super) fn over(&self, p: V3) -> bool {
        self.beside(p).any(|past| past > -2.0 * NEAR)
    }

    pub(super) fn brimmed(&self, p: V3) -> bool {
        self.beside(p).any(|past| past.abs() < SEAM)
    }

    pub(super) fn border(&self, from: V3, to: V3) -> Option<Clip> {
        let flat = self.host.iter().filter(|rim| rim.edge.round().is_none());
        let clips = flat.map(|rim| {
            let (out, up) = (rim.out(0.5), -rim.up());
            let beside = self.own.iter().filter(|own| own.out(0.5).dot(out) > 0.99);
            let lean = beside.filter_map(|own| own.lean).next();
            let (sin, cos) = lean.unwrap_or(FRAC_PI_2).sin_cos();
            Clip {
                at: rim.at(0.5),
                out: out * sin - up * cos,
                edge: true,
            }
        });
        nearest(clips, (from, to))
    }

    pub(super) fn slope(&self, index: usize, from: V3, to: V3) -> Option<Clip> {
        let rest = self.own.iter().enumerate().filter(|(at, _)| *at != index);
        let clips = rest.filter_map(|(_, rim)| {
            let (sin, cos) = rim.lean?.sin_cos();
            rim.edge.round().is_none().then(|| Clip {
                at: rim.at(0.5),
                out: rim.out(0.5) * sin - rim.up() * cos,
                edge: false,
            })
        });
        nearest(clips, (from, to))
    }
}
