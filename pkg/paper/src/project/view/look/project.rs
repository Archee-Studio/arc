use arc_machine::Design;
use arc_kernel::solid::Body;

pub(crate) use crate::ink::flat::Stroke;
use crate::layout::sheet::settled;
use crate::project::view::camera::Camera;
use crate::project::view::look::cuts::Shot;
use crate::project::view::look::etch;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Pass {
    Outside,
    Through,
}

#[must_use]
pub(crate) fn project(design: &Design, bodies: &[Body], camera: Camera, pass: Pass) -> Vec<Stroke> {
    let keep = vec![false; bodies.len()];
    let (etches, _) = etch::read(&design.root);
    let shot = Shot {
        root: &design.root,
        bodies,
        keep: &keep,
        excluded: &[],
        plain: &[],
        rooms: &[],
        threads: &[],
        etches: &etches,
        helices: &[],
        hexes: &[],
        rollings: &[],
        upper: false,
        level: false,
        flat: false,
        camera,
        hidden: pass == Pass::Through,
        bores: false,
    };
    settled(&shot.take(None).strokes)
}
