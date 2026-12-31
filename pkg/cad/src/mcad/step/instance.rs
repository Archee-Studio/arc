use std::fmt::Write as _;

use arc_kernel::mesh::{Brep, Surface};
use arc_kernel::solid::V3;

use crate::mcad::error::StepError;

const SAME_PT: f64 = 1e-6;
const SAME_VEC: f64 = 1e-5;
const EPS: f64 = 1e-9;

pub(crate) fn format_coords_list(points: &[V3]) -> Result<String, StepError> {
    let map_err = |err: std::fmt::Error| StepError::MalformedStep {
        reason: err.to_string(),
    };
    let mut body = String::with_capacity(points.len().saturating_mul(24));
    write!(body, "COORDINATES_LIST('',{},(", points.len()).map_err(map_err)?;
    for (idx, p) in points.iter().enumerate() {
        if idx > 0 {
            body.push(',');
        }
        let key = pt_key(*p);
        write!(body, "({},{},{})", key.0, key.1, key.2).map_err(map_err)?;
    }
    body.push_str("))");
    Ok(body)
}

pub(crate) fn format_triangulated_face(
    escaped_name: &str,
    coords_id: usize,
    npoints: usize,
    triangles: &[[usize; 3]],
) -> Result<String, StepError> {
    let map_err = |err: std::fmt::Error| StepError::MalformedStep {
        reason: err.to_string(),
    };
    let mut body = String::with_capacity(triangles.len().saturating_mul(18));
    write!(
        body,
        "TRIANGULATED_FACE('{escaped_name}',#{coords_id},{npoints},(),$,(),("
    )
    .map_err(map_err)?;
    for (idx, [a, b, c]) in triangles.iter().enumerate() {
        if idx > 0 {
            body.push(',');
        }
        write!(body, "({a},{b},{c})").map_err(map_err)?;
    }
    body.push_str("))");
    Ok(body)
}

pub(crate) fn real(value: f64) -> String {
    let value = if value.abs() < 1e-12 { 0.0 } else { value };
    let text = format!("{value:.10}");
    let text = text.trim_end_matches('0');
    if text == "-0." { "0." } else { text }.to_owned()
}

pub(crate) fn real_angle(value: f64) -> String {
    let value = if value.abs() < 1e-14 { 0.0 } else { value };
    let text = format!("{value:.12}");
    let text = text.trim_end_matches('0');
    if text == "-0." { "0." } else { text }.to_owned()
}

pub(crate) fn pt_key(p: V3) -> (String, String, String) {
    (real(p.x), real(p.y), real(p.z))
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct RigidFrame {
    pub(crate) origin: V3,
    pub(crate) axis: V3,
    pub(crate) side: V3,
}

impl RigidFrame {
    fn to_local(self, p: V3) -> V3 {
        let up = self.axis.cross(self.side).unit();
        let d = p - self.origin;
        V3::new(d.dot(self.side), d.dot(up), d.dot(self.axis))
    }

    fn dir_to_local(self, v: V3) -> V3 {
        let up = self.axis.cross(self.side).unit();
        V3::new(v.dot(self.side), v.dot(up), v.dot(self.axis))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct BrepTopoKey {
    corners: usize,
    edges: usize,
    shells: usize,
    faces: usize,
    surface_sig: Vec<(u8, u64, u64)>,
}

fn q4(v: f64) -> u64 {
    let rounded = (v * 1e4).round();
    if rounded == 0.0 { 0_u64 } else { rounded.to_bits() }
}

pub(crate) fn topo_key(brep: &Brep) -> BrepTopoKey {
    let mut faces = 0_usize;
    let mut surface_sig = Vec::new();
    for shell in &brep.shells {
        faces += shell.faces.len();
        for face in &shell.faces {
            let entry = match face.surface {
                Surface::Plane { .. } => (0, 0, 0),
                Surface::Cylinder { radius, .. } => (1, q4(radius), 0),
                Surface::Cone { radius, slope, .. } => (2, q4(radius), q4(slope.abs())),
                Surface::Sphere { radius, .. } => (3, q4(radius), 0),
                Surface::Torus { major, minor, .. } => (4, q4(major), q4(minor)),
            };
            surface_sig.push(entry);
        }
    }
    surface_sig.sort_unstable();
    BrepTopoKey {
        corners: brep.corners.len(),
        edges: brep.edges.len(),
        shells: brep.shells.len(),
        faces,
        surface_sig,
    }
}

fn centroid(brep: &Brep) -> V3 {
    if !brep.corners.is_empty() {
        let sum = brep
            .corners
            .iter()
            .copied()
            .fold(V3::default(), |acc, p| acc + p);
        let denom = u32::try_from(brep.corners.len()).map_or(1.0, f64::from);
        return sum * (1.0 / denom);
    }
    let mut sum = V3::default();
    let mut count = 0_u32;
    for shell in &brep.shells {
        for face in &shell.faces {
            let at = match face.surface {
                Surface::Plane { at, .. }
                | Surface::Cylinder { at, .. }
                | Surface::Cone { at, .. }
                | Surface::Sphere { at, .. }
                | Surface::Torus { at, .. } => at,
            };
            sum = sum + at;
            count = count.saturating_add(1);
        }
    }
    if count == 0 {
        V3::default()
    } else {
        sum * (1.0 / f64::from(count))
    }
}

pub(crate) fn canonical_frame(brep: &Brep) -> RigidFrame {
    let origin = centroid(brep);
    for shell in &brep.shells {
        for face in &shell.faces {
            let dir = match face.surface {
                Surface::Cylinder { axis, .. }
                | Surface::Cone { axis, .. }
                | Surface::Torus { axis, .. } => Some(axis),
                Surface::Plane { normal, .. } => Some(normal),
                Surface::Sphere { .. } => None,
            };
            if let Some(a) = dir
                && a.size() > EPS
            {
                let axis = a.unit();
                return RigidFrame {
                    origin,
                    axis,
                    side: axis.normal(),
                };
            }
        }
    }
    RigidFrame {
        origin,
        axis: V3::Z,
        side: V3::X,
    }
}

pub(crate) fn match_rigid(
    canon: &Brep,
    canon_frame: RigidFrame,
    cand: &Brep,
    cand_frame: RigidFrame,
) -> Option<RigidFrame> {
    if is_pure_sphere(canon) && is_pure_sphere(cand) {
        return match_spheres(canon, cand).map(|a_at| RigidFrame {
            origin: a_at,
            axis: V3::Z,
            side: V3::X,
        });
    }
    if close_local(canon, canon_frame, cand, cand_frame) {
        return Some(cand_frame);
    }
    let flipped = RigidFrame {
        origin: cand_frame.origin,
        axis: cand_frame.axis * -1.0,
        side: cand_frame.side,
    };
    if close_local(canon, canon_frame, cand, flipped) {
        return Some(flipped);
    }
    if canon.corners.len() >= 2 && cand.corners.len() == canon.corners.len() {
        let shifted = RigidFrame {
            origin: cand_frame.origin,
            axis: canon_frame.axis,
            side: canon_frame.side,
        };
        if close_local(canon, canon_frame, cand, shifted) {
            return Some(shifted);
        }
    }
    None
}

fn is_pure_sphere(brep: &Brep) -> bool {
    brep.corners.is_empty()
        && brep.edges.is_empty()
        && brep.shells.len() == 1
        && brep.shells.first().is_some_and(|s| {
            s.faces.len() == 1
                && s.faces
                    .first()
                    .is_some_and(|f| matches!(f.surface, Surface::Sphere { .. }))
        })
}

fn match_spheres(canon: &Brep, cand: &Brep) -> Option<V3> {
    let cf = canon.shells.first()?.faces.first()?;
    let af = cand.shells.first()?.faces.first()?;
    match (cf.surface, af.surface) {
        (Surface::Sphere { radius: c_r, .. }, Surface::Sphere { at: a_at, radius: a_r })
            if (c_r - a_r).abs() < SAME_PT && cf.outward == af.outward =>
        {
            Some(a_at)
        }
        _ => None,
    }
}

fn close_surface(a: Surface, fa: RigidFrame, b: Surface, fb: RigidFrame) -> bool {
    let same_pt = |pa: V3, pb: V3| (fa.to_local(pa) - fb.to_local(pb)).size() < SAME_PT;
    let same_dir = |da: V3, db: V3| (fa.dir_to_local(da) - fb.dir_to_local(db)).size() < SAME_VEC;
    match (a, b) {
        (Surface::Plane { at: a_at, normal: a_n }, Surface::Plane { at: b_at, normal: b_n }) => {
            same_pt(a_at, b_at) && same_dir(a_n, b_n)
        }
        (
            Surface::Cylinder { at: a_at, axis: a_ax, radius: a_r },
            Surface::Cylinder { at: b_at, axis: b_ax, radius: b_r },
        ) => (a_r - b_r).abs() < SAME_PT && same_pt(a_at, b_at) && same_dir(a_ax, b_ax),
        (
            Surface::Cone { at: a_at, axis: a_ax, radius: a_r, slope: a_s },
            Surface::Cone { at: b_at, axis: b_ax, radius: b_r, slope: b_s },
        ) => {
            (a_r - b_r).abs() < SAME_PT
                && (a_s - b_s).abs() < SAME_VEC
                && same_pt(a_at, b_at)
                && same_dir(a_ax, b_ax)
        }
        (Surface::Sphere { at: a_at, radius: a_r }, Surface::Sphere { at: b_at, radius: b_r }) => {
            (a_r - b_r).abs() < SAME_PT && same_pt(a_at, b_at)
        }
        (
            Surface::Torus { at: a_at, axis: a_ax, major: a_maj, minor: a_min },
            Surface::Torus { at: b_at, axis: b_ax, major: b_maj, minor: b_min },
        ) => {
            (a_maj - b_maj).abs() < SAME_PT
                && (a_min - b_min).abs() < SAME_PT
                && same_pt(a_at, b_at)
                && same_dir(a_ax, b_ax)
        }
        _ => false,
    }
}

fn close_local(a: &Brep, fa: RigidFrame, b: &Brep, fb: RigidFrame) -> bool {
    if a.corners.len() != b.corners.len()
        || a.edges.len() != b.edges.len()
        || a.shells.len() != b.shells.len()
    {
        return false;
    }
    if a.corners
        .iter()
        .zip(&b.corners)
        .any(|(pa, pb)| (fa.to_local(*pa) - fb.to_local(*pb)).size() > SAME_PT)
    {
        return false;
    }
    for (ea, eb) in a.edges.iter().zip(&b.edges) {
        if ea.ends != eb.ends || ea.points.len() != eb.points.len() {
            return false;
        }
        if ea
            .points
            .iter()
            .zip(&eb.points)
            .any(|(pa, pb)| (fa.to_local(*pa) - fb.to_local(*pb)).size() > SAME_PT)
        {
            return false;
        }
    }
    for (sa, sb) in a.shells.iter().zip(&b.shells) {
        if sa.faces.len() != sb.faces.len() || (sa.volume - sb.volume).abs() > 1e-3 {
            return false;
        }
        for (fc_a, fc_b) in sa.faces.iter().zip(&sb.faces) {
            if fc_a.outward != fc_b.outward
                || fc_a.loops != fc_b.loops
                || !close_surface(fc_a.surface, fa, fc_b.surface, fb)
            {
                return false;
            }
        }
    }
    true
}
