use arc_design::Design;
use arc_solid::{Body, V3};

use super::super::open::Made;
use super::super::settled;
use super::cuts::Shot;
use super::etch;
use crate::camera::Camera;
use crate::flat::Stroke;
use crate::sight::{Plane, Scene, see};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pass {
    Outside,
    Through,
    Section(V3),
    Slice(V3),
}

#[must_use]
pub fn project(design: &Design, bodies: &[Body], camera: Camera, pass: Pass) -> Vec<Stroke> {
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
        camera,
        hidden: pass == Pass::Through,
        bores: false,
    };
    let (at, only_cut) = match pass {
        Pass::Outside | Pass::Through => return settled(&shot.take(None).strokes),
        Pass::Section(at) => (at, false),
        Pass::Slice(at) => (at, true),
    };
    let seen = see(&Scene {
        bodies,
        whole: &keep,
        camera,
        plane: Some(Plane {
            at,
            toward: camera.toward,
        }),
        hidden: false,
        bores: false,
        only_cut,
        plain: &[],
        rooms: &[],
        ribs: &[],
    });
    settled(&Made::new(seen).strokes)
}
