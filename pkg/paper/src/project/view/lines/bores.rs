use std::f64::consts::TAU;

use arc_kernel::solid::{Body, Leaf, Outline, Shape, V3};

pub(crate) use crate::ink::flat::{P2, Stroke};
use crate::project::view::camera::Camera;
use crate::project::view::lines::clip::Clip;
use crate::project::view::lines::{Center, NEAR};

const MIN_DOT: f64 = 0.15;
const MAX_DOT: f64 = 0.99;
const END_ON: f64 = 1.0 + 1e-9;
const PERP_TOL: f64 = 0.15;
const RAD_TOL: f64 = 0.05;
const EDGE: f64 = 0.15;

fn cylinder_radius(outline: &Outline) -> Option<f64> {
    let (_, high) = outline.bounds();
    let r = high.1;
    if !r.is_finite() || r <= NEAR {
        return None;
    }
    let flat_top = outline.edges().any(|edge| {
        (edge.a.1 - r).abs() < RAD_TOL
            && (edge.b.1 - r).abs() < RAD_TOL
            && (edge.a.0 - edge.b.0).abs() > NEAR
    });
    flat_top.then_some(r)
}

pub(crate) fn cone(outline: &Outline) -> bool {
    outline.vertices.len() == 3
        && outline.edges().all(|edge| edge.bulge.abs() < 1e-6)
        && !outline
            .edges()
            .any(|edge| (edge.a.1 - edge.b.1).abs() < 1e-6 && edge.a.1 > NEAR)
        && outline
            .vertices
            .iter()
            .filter(|v| v.y.abs() <= NEAR)
            .count()
            >= 2
}

struct Mouth {
    at: V3,
    along: V3,
    radius: f64,
}

fn mouths(cut: &Leaf, host: &Leaf, camera: &Camera, most: f64) -> Option<Vec<Mouth>> {
    let Shape::Turn {
        outline: cut_out,
        sweep: cut_sweep,
    } = &cut.shape
    else {
        return None;
    };
    let Shape::Turn {
        outline: host_out,
        sweep: host_sweep,
    } = &host.shape
    else {
        return None;
    };
    if !cut.cut || *cut_sweep < TAU - 1e-6 || *host_sweep < TAU - 1e-6 {
        return None;
    }
    let d = cut.pose.x.unit();
    let dot = d.dot(camera.toward).abs();
    if !(MIN_DOT..=most).contains(&dot) {
        return None;
    }
    let axis = host.pose.x.unit();
    if d.dot(axis).abs() > PERP_TOL {
        return None;
    }
    let cut_r = cylinder_radius(cut_out)?;
    let host_r = cylinder_radius(host_out)?;
    if cut_r >= host_r * 0.5 {
        return None;
    }
    let (cut_lo, cut_hi) = cut_out.bounds();
    let mid = cut.pose.apply(V3::X * f64::midpoint(cut_lo.0, cut_hi.0));
    let delta = mid - host.pose.at;
    let d_perp = d - axis * d.dot(axis);
    let m_perp = delta - axis * delta.dot(axis);
    let a = d_perp.dot(d_perp);
    if a <= 1e-9 {
        return None;
    }
    let b = 2.0 * m_perp.dot(d_perp);
    let c = m_perp.dot(m_perp) - host_r * host_r;
    let disc = b.mul_add(b, -(4.0 * a * c));
    if disc <= 0.0 {
        return None;
    }
    let root = disc.sqrt();
    let t0 = (-b - root) / (2.0 * a);
    let t1 = (-b + root) / (2.0 * a);
    let (host_lo, host_hi) = host_out.bounds();
    let half_cut = (cut_hi.0 - cut_lo.0) / 2.0 + NEAR;
    let hits = [t0, t1]
        .into_iter()
        .filter(|t| t.abs() <= half_cut)
        .map(|t| mid + d * t)
        .filter(|hit| {
            let axial = (*hit - host.pose.at).dot(axis);
            axial >= host_lo.0 + NEAR && axial <= host_hi.0 - NEAR
        });
    Some(
        hits.map(|at| Mouth {
            at,
            along: axis * cut_r,
            radius: cut_r,
        })
        .collect(),
    )
}

fn near_stroke(center: P2, radius: f64, strokes: &[Stroke]) -> bool {
    let slack = radius + NEAR;
    strokes.iter().any(|stroke| {
        (0..=16).any(|step| stroke.path.at(f64::from(step) / 16.0).to(center) <= slack)
    })
}

pub(crate) fn entry(body: &Body, cut: &Leaf, camera: &Camera) -> Option<(V3, f64)> {
    let found = all(body, cut, camera, (MAX_DOT, false));
    nearest(found.iter(), camera).map(|mouth| (mouth.at, mouth.radius))
}

fn nearest<'a>(found: impl Iterator<Item = &'a Mouth>, camera: &Camera) -> Option<&'a Mouth> {
    found.max_by(|a, b| camera.toward.dot(a.at).total_cmp(&camera.toward.dot(b.at)))
}

fn all(body: &Body, cut: &Leaf, camera: &Camera, (most, bored): (f64, bool)) -> Vec<Mouth> {
    let hosts = body.leaves.iter().filter(|leaf| !leaf.fill && (bored || !leaf.cut));
    hosts
        .filter_map(|host| mouths(cut, host, camera, most))
        .flatten()
        .collect()
}

const SIDE_ON: f64 = 0.2;

pub(crate) fn push(
    body: &Body,
    cut: &Leaf,
    camera: &Camera,
    strokes: &[Stroke],
    clip: &Clip,
    out: &mut Vec<Center>,
) {
    if cut.pose.x.dot(camera.toward).abs() < SIDE_ON {
        return;
    }
    let found = all(body, cut, camera, (END_ON, true));
    let edge = |p: V3| {
        let flat = camera.flat(p);
        let mut paths = strokes.iter().map(|stroke| &stroke.path);
        paths.any(|path| (0..=64).any(|step| path.at(f64::from(step) / 64.0).to(flat) < EDGE))
    };
    let drawn = found
        .iter()
        .filter(|mouth| edge(mouth.at + mouth.along) && edge(mouth.at - mouth.along));
    let own = all(body, cut, camera, (END_ON, false));
    let Some(mouth) = nearest(drawn, camera).or_else(|| nearest(own.iter(), camera)) else {
        return;
    };
    let (at, r) = (mouth.at, mouth.radius);
    let flat = camera.flat(at);
    if !near_stroke(flat, r, strokes) {
        return;
    }
    let depth = camera.toward.dot(at);
    if out.iter().any(|existing| match existing {
        Center::Cross(p, _) => p.to(flat) < NEAR,
        _ => false,
    }) {
        return;
    }
    clip.push(Center::Cross(flat, [r; 4]), depth, None, out);
}
