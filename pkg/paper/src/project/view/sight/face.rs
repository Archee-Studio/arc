use arc_kernel::solid::{Body, Last, Shade, slice};

use crate::ink::flat::{Box2, Ink, P2, Path2, Stroke, sampled};
use crate::project::view::camera::Camera;
use crate::project::view::section;
use crate::project::view::sight::{Plane, SKIN, Scene, project};

const LOOP_STEPS: u32 = 24;
const PROBES: [f64; 5] = [0.15, 0.32, 0.5, 0.68, 0.85];

fn in_poly(poly: &[P2], p: P2) -> bool {
    let next = poly.iter().cycle().skip(1);
    poly.iter()
        .zip(next)
        .filter(|(a, b)| {
            (a.y > p.y) != (b.y > p.y)
                && p.x < (b.x - a.x).mul_add((p.y - a.y) / (b.y - a.y), a.x)
        })
        .count()
        % 2
        == 1
}

fn in_loops(polys: &[Vec<P2>], p: P2) -> bool {
    polys.iter().filter(|poly| in_poly(poly, p)).count() % 2 == 1
}

pub(super) fn missing_leaves(
    body: &Body,
    shade: &Shade<'_>,
    faces: &[Path2],
    camera: &Camera,
    plane: Plane,
) -> bool {
    if faces.is_empty() {
        return false;
    }
    let polys: Vec<Vec<P2>> = section::loops(faces)
        .iter()
        .map(|ring| sampled(ring, LOOP_STEPS))
        .filter(|poly| poly.len() >= 3)
        .collect();
    let Camera { right, up, toward } = *camera;
    let depth = toward.dot(plane.at);
    let last = Last::default();
    for leaf in body.leaves.iter().filter(|leaf| {
        !leaf.cut
            && !leaf.path.is_empty()
            && matches!(leaf.shape, arc_kernel::solid::Shape::Extrude { .. })
            && plane.holds(&leaf.bounds)
    }) {
        let Some(flat) = Box2::around(leaf.bounds.corners().map(|p| camera.flat(p))) else {
            continue;
        };
        let (dx, dy) = (flat.high.x - flat.low.x, flat.high.y - flat.low.y);
        if dx < 1e-4 || dy < 1e-4 {
            continue;
        }
        let mut covered = 0_usize;
        let mut uncovered = 0_usize;
        for fx in PROBES {
            for fy in PROBES {
                let u = dx.mul_add(fx, flat.low.x);
                let v = dy.mul_add(fy, flat.low.y);
                let p = P2::new(u, v);
                let on_plane = right * u + up * v + toward * depth;
                let world = on_plane - toward * SKIN;
                if leaf.contains(world) && body.contains(world) && !shade.blocks(on_plane, None, &last) {
                    if in_loops(&polys, p) {
                        covered += 1;
                    } else {
                        uncovered += 1;
                    }
                }
            }
        }
        if covered == 0 && uncovered >= 2 {
            return true;
        }
    }
    false
}

pub(super) fn fill_missing(
    scene: &Scene<'_>,
    (shade, body, plane): (&Shade<'_>, &Body, Plane),
    over: &[Path2],
    faces: &mut Vec<Path2>,
) {
    let Camera { right, up, toward } = scene.camera;
    let last = Last::default();
    let open = |p: P2| {
        let p = right * p.x + up * p.y + toward * toward.dot(plane.at);
        body.contains(p - toward * SKIN) && !shade.blocks(p, None, &last)
    };
    let leaves = body.leaves.iter().filter(|leaf| !leaf.path.is_empty());
    let mut own: Vec<Path2> = faces.clone();
    own.extend(
        leaves
            .flat_map(|leaf| std::iter::once(leaf.clone()).chain(leaf.shells()))
            .flat_map(|leaf| slice(&leaf, plane.at, plane.toward))
            .filter_map(|curve| project(&curve, &scene.camera, 0.0, 1.0)),
    );
    if let Some(whole) = section::redrawn(&own, over, &open) {
        *faces = whole;
    }
}

pub(super) fn mend(
    scene: &Scene<'_>,
    (shade, body, plane): (&Shade<'_>, &Body, Plane),
    over: &[Path2],
    (faces, strokes): (&mut Vec<Path2>, &mut Vec<Stroke>),
) {
    let Camera { right, up, toward } = scene.camera;
    let last = Last::default();
    let open = |p: P2| {
        let p = right * p.x + up * p.y + toward * toward.dot(plane.at);
        body.contains(p - toward * SKIN) && !shade.blocks(p, None, &last)
    };
    *faces = section::rims(faces, over, &open);
    if !section::closed(faces) {
        let leaves = body.leaves.iter().filter(|leaf| !leaf.path.is_empty());
        let own: Vec<Path2> = leaves
            .flat_map(|leaf| std::iter::once(leaf.clone()).chain(leaf.shells()))
            .flat_map(|leaf| slice(&leaf, plane.at, plane.toward))
            .filter_map(|curve| project(&curve, &scene.camera, 0.0, 1.0))
            .collect();
        if let Some(whole) = section::redrawn(&own, over, &open) {
            *faces = whole;
        }
    }
    if section::closed(faces) {
        let bare = section::undrawn(faces, strokes);
        strokes.extend(bare.into_iter().map(|path| Stroke {
            ink: Ink::Outline,
            path,
        }));
    }
}
