use arc_kernel::solid::{Body, Last, Shade, slice};

use crate::ink::flat::{Ink, P2, Path2, Stroke};
use crate::project::view::camera::Camera;
use crate::project::view::section;
use crate::project::view::sight::{Plane, SKIN, Scene, project};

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
