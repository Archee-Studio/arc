use arc_kernel::solid::{Body, Box3, Leaf};

use crate::ink::flat::{Box2, P2, Stroke};
use crate::project::view::camera::Camera;
use crate::project::view::detail::clipped;
use crate::project::view::lines::Center;
use crate::project::view::look::Shot;
use crate::project::view::open::{self, Made, Piece, matches_prefix};
use crate::project::view::sight::{Glimpse, Plane};

fn box_has(bounds: Box2, p: P2) -> bool {
    p.x >= bounds.low.x && p.x <= bounds.high.x && p.y >= bounds.low.y && p.y <= bounds.high.y
}

fn crop(
    made: Made,
    bodies: &[Body],
    camera: &Camera,
    plane: Plane,
    around: Box3,
    target: String,
    (pad, scale): (f64, f64),
) -> (Made, Option<Piece>) {
    let Some(bounds) = Box2::around(around.corners().map(|p| camera.flat(p))) else {
        return (made, None);
    };
    let padded = Box2 {
        low: bounds.low.shift(-pad, -pad),
        high: bounds.high.shift(pad, pad),
    };
    let corners = vec![
        P2::new(padded.low.x, padded.low.y),
        P2::new(padded.high.x, padded.low.y),
        P2::new(padded.high.x, padded.high.y),
        P2::new(padded.low.x, padded.high.y),
    ];
    let piece = Piece::with_corners(
        Some(plane),
        corners.clone(),
        corners,
        Some(padded),
        *camera,
        Vec::new(),
        target,
    );
    let opened = vec![true; bodies.len()];
    let whole_kept = vec![false; bodies.len()];
    let cropped = open::mend(
        Made::default(),
        &piece,
        (bodies, &opened, &whole_kept),
        (camera, plane),
        &made,
        scale,
    );
    (cropped, Some(piece))
}

pub(super) struct Near {
    index: Vec<usize>,
    pub(super) bodies: Vec<Body>,
    pub(super) keep: Vec<bool>,
    excluded: Vec<bool>,
}

impl Near {
    pub(super) fn of(shot: &Shot<'_>, bounds: &Box3, plane: Plane) -> Self {
        let cut = |b: &Box3| !plane.clears(b) && !plane.back().clears(b);
        let index: Vec<usize> = shot
            .bodies
            .iter()
            .enumerate()
            .filter(|(_, body)| body.bounds().is_some_and(|b| b.meets(bounds, 0.0) && cut(&b)))
            .map(|(index, _)| index)
            .collect();
        let pick = |flags: &[bool]| {
            index
                .iter()
                .map(|index| flags.get(*index).copied().unwrap_or_default())
                .collect()
        };
        Self {
            bodies: index
                .iter()
                .filter_map(|index| shot.bodies.get(*index).cloned())
                .collect(),
            keep: pick(shot.keep),
            excluded: pick(shot.excluded),
            index,
        }
    }

    pub(super) fn cut(
        &self,
        shot: Shot<'_>,
        plane: Plane,
        bounds: Box3,
        target: String,
        size: (f64, f64),
    ) -> (Made, Option<Box2>, Option<Piece>) {
        let camera = shot.camera;
        let here = |path: &str| {
            let own = |leaf: &Leaf| matches_prefix(&leaf.path, path);
            self.bodies
                .iter()
                .any(|body| matches_prefix(path, &body.path) || body.leaves.iter().any(own))
        };
        let threads: Vec<_> = shot
            .threads
            .iter()
            .filter(|own| here(&own.path))
            .cloned()
            .collect();
        let hexes: Vec<_> = shot
            .hexes
            .iter()
            .filter(|own| here(&own.path))
            .cloned()
            .collect();
        let made = Shot {
            bodies: &self.bodies,
            threads: &threads,
            hexes: &hexes,
            keep: &self.keep,
            excluded: &self.excluded,
            helices: &[],
            flat: true,
            ..shot
        }
        .take(Some(plane));
        let (mut made, piece) = crop(made, &self.bodies, &camera, plane, bounds, target, size);
        let faces = made
            .cut
            .iter()
            .flat_map(|(_, loops)| loops.iter().flatten());
        let shown = bounds.corners().map(|p| camera.flat(p));
        let limit = Box2::around(faces.map(|(p, _)| *p).chain(shown));
        for (index, _) in &made.cut {
            if let Some((body, tip)) = self.bodies.get(*index).zip(made.tips.get_mut(*index)) {
                let level = camera.toward * camera.toward.dot(plane.at);
                tip.spots
                    .retain(|p| body.contains(camera.right * p.x + camera.up * p.y + level));
            }
        }
        for (index, _) in &mut made.cut {
            if let Some(whole) = self.index.get(*index) {
                *index = *whole;
            }
        }
        let mut tips = vec![Glimpse::default(); shot.bodies.len()];
        for (tip, whole) in made.tips.into_iter().zip(&self.index) {
            if let Some(slot) = tips.get_mut(*whole) {
                *slot = tip;
            }
        }
        made.tips = tips;
        (made, limit, piece)
    }
}

pub(super) fn clip_strokes(strokes: Vec<Stroke>, bounds: Box2) -> Vec<Stroke> {
    let has = |p: P2| box_has(bounds, p);
    let mut out = Vec::new();
    for stroke in strokes {
        for path in clipped(&stroke.path, &has) {
            out.push(Stroke {
                ink: stroke.ink,
                path,
            });
        }
    }
    out
}

pub(super) fn clip_centers(centers: Vec<Center>, bounds: Box2) -> Vec<Center> {
    let has = |p: P2| box_has(bounds, p);
    let mut out = Vec::new();
    for center in centers {
        match center {
            Center::Path(path) => {
                for part in clipped(&path, &has) {
                    out.push(Center::Path(part));
                }
            }
            Center::Hidden(path) => {
                for part in clipped(&path, &has) {
                    out.push(Center::Hidden(part));
                }
            }
            Center::Cross(p, arms) => {
                if has(p) {
                    let [right, up, left, down] = arms;
                    let arms = [
                        right.min(bounds.high.x - p.x),
                        up.min(bounds.high.y - p.y),
                        left.min(p.x - bounds.low.x),
                        down.min(p.y - bounds.low.y),
                    ];
                    out.push(Center::Cross(p, arms));
                }
            }
            other => out.push(other),
        }
    }
    out
}
