use std::f64::consts::PI;

use crate::geom::{BrepArena, Face, FacePatch, SolidId, SolidKind, Surface, Transform3, Vec3};

use crate::mesh::error::MeshError;
use crate::mesh::tri::mesh::TriMesh;
use crate::mesh::tri::tessellate_box::tessellate_box;

const STATION_EPS: f64 = 1e-10;
const MIN_SEGMENTS: usize = 12;
const MAX_SEGMENTS: usize = 512;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TessOptions {
    pub chord_tol: f64,
    pub angular_tol_rad: f64,
}

impl Default for TessOptions {
    fn default() -> Self {
        Self { chord_tol: 1e-4, angular_tol_rad: PI / 16.0 }
    }
}

pub fn tessellate_solid(
    arena: &BrepArena,
    solid_id: SolidId,
    options: TessOptions,
) -> Result<TriMesh, MeshError> {
    if !options.chord_tol.is_finite() || options.chord_tol <= 0.0 {
        return Err(MeshError::InvalidTolerance { name: "chord_tol", value: options.chord_tol });
    }
    if !options.angular_tol_rad.is_finite() || options.angular_tol_rad <= 0.0 {
        return Err(MeshError::InvalidTolerance {
            name: "angular_tol_rad",
            value: options.angular_tol_rad,
        });
    }

    let solid = arena.solid(solid_id)?;
    let faces = arena.active_faces(solid_id)?;
    let mut mesh = TriMesh::default();

    match solid.kind {
        SolidKind::Cylinder { radius, height } => {
            tessellate_cylinder(&mut mesh, &faces, radius, height, &solid.pose, options)?;
        }
        SolidKind::Tube { inner_radius, outer_radius, height } => {
            tessellate_tube(
                &mut mesh,
                &faces,
                inner_radius,
                outer_radius,
                height,
                &solid.pose,
                options,
            )?;
        }
        SolidKind::Frustum { base_radius, top_radius, height } => {
            tessellate_frustum(
                &mut mesh,
                &faces,
                base_radius,
                top_radius,
                height,
                &solid.pose,
                options,
            )?;
        }
        SolidKind::Box { size } => {
            tessellate_box(&mut mesh, &faces, size, &solid.pose)?;
        }
    }

    Ok(mesh)
}

fn segment_count(max_radius: f64, options: TessOptions) -> usize {
    let by_angle = (2.0 * PI / options.angular_tol_rad).ceil();
    let ratio = (1.0 - options.chord_tol / max_radius).clamp(-1.0, 1.0);
    let dtheta = 2.0 * ratio.acos();
    let by_chord = if dtheta > STATION_EPS { (2.0 * PI / dtheta).ceil() } else { 0.0 };
    let needed = by_angle.max(by_chord);
    let clamped = needed.clamp(12.0, 512.0);
    let mut seg = MIN_SEGMENTS;
    while seg < MAX_SEGMENTS {
        let Ok(seg_u32) = u32::try_from(seg) else {
            break;
        };
        if f64::from(seg_u32) >= clamped {
            break;
        }
        seg += 1;
    }
    seg
}

pub(crate) fn sort_and_dedup(values: &mut Vec<f64>) {
    values.sort_by(f64::total_cmp);
    let mut out: Vec<f64> = Vec::with_capacity(values.len());
    for v in values.iter().copied() {
        if v.is_finite() && out.last().is_none_or(|prev| (v - prev).abs() > STATION_EPS) {
            out.push(v);
        }
    }
    *values = out;
}

fn build_theta_stations(faces: &[&Face], max_radius: f64, options: TessOptions) -> Vec<f64> {
    let n_seg = segment_count(max_radius, options);
    let mut thetas = Vec::with_capacity(n_seg + faces.len() * 2);
    let two_pi = 2.0 * PI;
    for k in 0..n_seg {
        if let (Ok(k_u32), Ok(n_u32)) = (u32::try_from(k), u32::try_from(n_seg)) {
            thetas.push(two_pi * f64::from(k_u32) / f64::from(n_u32));
        }
    }
    for f in faces {
        let (t0, t1) = match f.patch {
            FacePatch::Band { theta_start, theta_end, .. }
            | FacePatch::Disk { theta_start, theta_end, .. }
            | FacePatch::Annulus { theta_start, theta_end, .. } => (theta_start, theta_end),
            FacePatch::Rect { .. } => continue,
        };
        if t0 < two_pi - STATION_EPS {
            thetas.push(t0);
        }
        if t1 < two_pi - STATION_EPS {
            thetas.push(t1);
        }
    }
    sort_and_dedup(&mut thetas);
    thetas
}

pub(crate) fn find_station(stations: &[f64], target: f64) -> Option<usize> {
    stations.iter().position(|v| (v - target).abs() <= STATION_EPS)
}

fn theta_range_steps(stations: &[f64], start: f64, end: f64) -> Vec<(usize, usize)> {
    let two_pi = 2.0 * PI;
    let n = stations.len();
    let mut steps = Vec::new();
    for i in 0..n {
        let Some(&t0) = stations.get(i) else {
            continue;
        };
        let next_i = (i + 1) % n;
        let t1 = if next_i == 0 {
            two_pi
        } else {
            match stations.get(next_i) {
                Some(&v) => v,
                None => continue,
            }
        };
        let mid = 0.5 * (t0 + t1);
        if mid > start - STATION_EPS && mid < end + STATION_EPS {
            steps.push((i, next_i));
        }
    }
    steps
}

fn is_top_cap(face: &Face, pose: &Transform3, height: f64) -> bool {
    if let Surface::Plane { origin, .. } = face.surface {
        let top_world = pose.apply_point(Vec3::new(0.0, 0.0, height));
        origin.distance(top_world) < 1e-6 * height.max(1.0)
    } else {
        false
    }
}

fn tessellate_cylinder(
    mesh: &mut TriMesh,
    faces: &[&Face],
    radius: f64,
    height: f64,
    pose: &Transform3,
    options: TessOptions,
) -> Result<(), MeshError> {
    let mut zs = vec![0.0, height];
    for f in faces {
        if let FacePatch::Band { z_min, z_max, .. } = f.patch {
            zs.push(z_min);
            zs.push(z_max);
        }
    }
    sort_and_dedup(&mut zs);
    let thetas = build_theta_stations(faces, radius, options);

    let v_bot_c = mesh.push_vertex(pose.apply_point(Vec3::ZERO))?;
    let v_top_c = mesh.push_vertex(pose.apply_point(Vec3::new(0.0, 0.0, height)))?;

    let mut rings = Vec::with_capacity(zs.len());
    for &z in &zs {
        let mut ring = Vec::with_capacity(thetas.len());
        for &th in &thetas {
            let (s, c) = th.sin_cos();
            ring.push(mesh.push_vertex(pose.apply_point(Vec3::new(radius * c, radius * s, z)))?);
        }
        rings.push(ring);
    }

    let z_last = zs.len().saturating_sub(1);
    for f in faces {
        match f.patch {
            FacePatch::Band { z_min, z_max, theta_start, theta_end } => {
                let (Some(iz0), Some(iz1)) = (find_station(&zs, z_min), find_station(&zs, z_max))
                else {
                    continue;
                };
                let steps = theta_range_steps(&thetas, theta_start, theta_end);
                for iz in iz0..iz1 {
                    let (Some(r0), Some(r1)) = (rings.get(iz), rings.get(iz + 1)) else {
                        continue;
                    };
                    for &(t0, t1) in &steps {
                        if let (Some(&p00), Some(&p10), Some(&p11), Some(&p01)) =
                            (r0.get(t0), r0.get(t1), r1.get(t1), r1.get(t0))
                        {
                            mesh.push_triangle([p00, p10, p11], f.topo.id)?;
                            mesh.push_triangle([p00, p11, p01], f.topo.id)?;
                        }
                    }
                }
            }
            FacePatch::Disk { theta_start, theta_end, .. } => {
                let steps = theta_range_steps(&thetas, theta_start, theta_end);
                if is_top_cap(f, pose, height) {
                    if let Some(top_ring) = rings.get(z_last) {
                        for &(t0, t1) in &steps {
                            if let (Some(&p0), Some(&p1)) = (top_ring.get(t0), top_ring.get(t1)) {
                                mesh.push_triangle([v_top_c, p0, p1], f.topo.id)?;
                            }
                        }
                    }
                } else if let Some(bot_ring) = rings.first() {
                    for &(t0, t1) in &steps {
                        if let (Some(&p0), Some(&p1)) = (bot_ring.get(t0), bot_ring.get(t1)) {
                            mesh.push_triangle([v_bot_c, p1, p0], f.topo.id)?;
                        }
                    }
                }
            }
            _ => {}
        }
    }
    Ok(())
}

fn tessellate_tube(
    mesh: &mut TriMesh,
    faces: &[&Face],
    inner_radius: f64,
    outer_radius: f64,
    height: f64,
    pose: &Transform3,
    options: TessOptions,
) -> Result<(), MeshError> {
    let mut zs = vec![0.0, height];
    for f in faces {
        if let FacePatch::Band { z_min, z_max, .. } = f.patch {
            zs.push(z_min);
            zs.push(z_max);
        }
    }
    sort_and_dedup(&mut zs);
    let thetas = build_theta_stations(faces, outer_radius, options);

    let mut outer_rings = Vec::with_capacity(zs.len());
    let mut inner_rings = Vec::with_capacity(zs.len());
    for &z in &zs {
        let mut o_ring = Vec::with_capacity(thetas.len());
        let mut i_ring = Vec::with_capacity(thetas.len());
        for &th in &thetas {
            let (s, c) = th.sin_cos();
            o_ring.push(
                mesh.push_vertex(pose.apply_point(Vec3::new(outer_radius * c, outer_radius * s, z)))?,
            );
            i_ring.push(
                mesh.push_vertex(pose.apply_point(Vec3::new(inner_radius * c, inner_radius * s, z)))?,
            );
        }
        outer_rings.push(o_ring);
        inner_rings.push(i_ring);
    }

    let z_last = zs.len().saturating_sub(1);
    for f in faces {
        match (f.surface, f.patch) {
            (
                Surface::Cylinder { outward, .. },
                FacePatch::Band { z_min, z_max, theta_start, theta_end },
            ) => {
                let (Some(iz0), Some(iz1)) = (find_station(&zs, z_min), find_station(&zs, z_max))
                else {
                    continue;
                };
                let steps = theta_range_steps(&thetas, theta_start, theta_end);
                let rings = if outward { &outer_rings } else { &inner_rings };
                for iz in iz0..iz1 {
                    let (Some(r0), Some(r1)) = (rings.get(iz), rings.get(iz + 1)) else {
                        continue;
                    };
                    for &(t0, t1) in &steps {
                        if let (Some(&p00), Some(&p10), Some(&p11), Some(&p01)) =
                            (r0.get(t0), r0.get(t1), r1.get(t1), r1.get(t0))
                        {
                            if outward {
                                mesh.push_triangle([p00, p10, p11], f.topo.id)?;
                                mesh.push_triangle([p00, p11, p01], f.topo.id)?;
                            } else {
                                mesh.push_triangle([p00, p11, p10], f.topo.id)?;
                                mesh.push_triangle([p00, p01, p11], f.topo.id)?;
                            }
                        }
                    }
                }
            }
            (Surface::Plane { .. }, FacePatch::Annulus { theta_start, theta_end, .. }) => {
                let steps = theta_range_steps(&thetas, theta_start, theta_end);
                if is_top_cap(f, pose, height) {
                    if let (Some(o_r), Some(i_r)) = (outer_rings.get(z_last), inner_rings.get(z_last)) {
                        for &(t0, t1) in &steps {
                            if let (Some(&o0), Some(&o1), Some(&i0), Some(&i1)) =
                                (o_r.get(t0), o_r.get(t1), i_r.get(t0), i_r.get(t1))
                            {
                                mesh.push_triangle([i0, o0, o1], f.topo.id)?;
                                mesh.push_triangle([i0, o1, i1], f.topo.id)?;
                            }
                        }
                    }
                } else if let (Some(o_r), Some(i_r)) = (outer_rings.first(), inner_rings.first()) {
                    for &(t0, t1) in &steps {
                        if let (Some(&o0), Some(&o1), Some(&i0), Some(&i1)) =
                            (o_r.get(t0), o_r.get(t1), i_r.get(t0), i_r.get(t1))
                        {
                            mesh.push_triangle([i0, o1, o0], f.topo.id)?;
                            mesh.push_triangle([i0, i1, o1], f.topo.id)?;
                        }
                    }
                }
            }
            _ => {}
        }
    }
    Ok(())
}

fn tessellate_frustum(
    mesh: &mut TriMesh,
    faces: &[&Face],
    base_radius: f64,
    top_radius: f64,
    height: f64,
    pose: &Transform3,
    options: TessOptions,
) -> Result<(), MeshError> {
    let mut zs = vec![0.0, height];
    for f in faces {
        if let FacePatch::Band { z_min, z_max, .. } = f.patch {
            zs.push(z_min);
            zs.push(z_max);
        }
    }
    sort_and_dedup(&mut zs);
    let max_r = base_radius.max(top_radius);
    let thetas = build_theta_stations(faces, max_r, options);

    let v_bot_c = mesh.push_vertex(pose.apply_point(Vec3::ZERO))?;
    let v_top_c = mesh.push_vertex(pose.apply_point(Vec3::new(0.0, 0.0, height)))?;

    let mut rings: Vec<Option<Vec<u32>>> = Vec::with_capacity(zs.len());
    for &z in &zs {
        let r = base_radius + (top_radius - base_radius) * (z / height);
        if r <= STATION_EPS {
            rings.push(None);
        } else {
            let mut ring = Vec::with_capacity(thetas.len());
            for &th in &thetas {
                let (s, c) = th.sin_cos();
                ring.push(mesh.push_vertex(pose.apply_point(Vec3::new(r * c, r * s, z)))?);
            }
            rings.push(Some(ring));
        }
    }

    let z_last = zs.len().saturating_sub(1);
    for f in faces {
        match f.patch {
            FacePatch::Band { z_min, z_max, theta_start, theta_end } => {
                let (Some(iz0), Some(iz1)) = (find_station(&zs, z_min), find_station(&zs, z_max))
                else {
                    continue;
                };
                let steps = theta_range_steps(&thetas, theta_start, theta_end);
                for iz in iz0..iz1 {
                    let (Some(low), Some(high)) = (rings.get(iz), rings.get(iz + 1)) else {
                        continue;
                    };
                    match (low, high) {
                        (Some(r0), Some(r1)) => {
                            for &(t0, t1) in &steps {
                                if let (Some(&p00), Some(&p10), Some(&p11), Some(&p01)) =
                                    (r0.get(t0), r0.get(t1), r1.get(t1), r1.get(t0))
                                {
                                    mesh.push_triangle([p00, p10, p11], f.topo.id)?;
                                    mesh.push_triangle([p00, p11, p01], f.topo.id)?;
                                }
                            }
                        }
                        (None, Some(r1)) => {
                            for &(t0, t1) in &steps {
                                if let (Some(&p0), Some(&p1)) = (r1.get(t0), r1.get(t1)) {
                                    mesh.push_triangle([v_bot_c, p1, p0], f.topo.id)?;
                                }
                            }
                        }
                        (Some(r0), None) => {
                            for &(t0, t1) in &steps {
                                if let (Some(&p0), Some(&p1)) = (r0.get(t0), r0.get(t1)) {
                                    mesh.push_triangle([p0, p1, v_top_c], f.topo.id)?;
                                }
                            }
                        }
                        (None, None) => {}
                    }
                }
            }
            FacePatch::Disk { theta_start, theta_end, .. } => {
                let steps = theta_range_steps(&thetas, theta_start, theta_end);
                if is_top_cap(f, pose, height) {
                    if let Some(Some(top_ring)) = rings.get(z_last) {
                        for &(t0, t1) in &steps {
                            if let (Some(&p0), Some(&p1)) = (top_ring.get(t0), top_ring.get(t1)) {
                                mesh.push_triangle([v_top_c, p0, p1], f.topo.id)?;
                            }
                        }
                    }
                } else if let Some(Some(bot_ring)) = rings.first() {
                    for &(t0, t1) in &steps {
                        if let (Some(&p0), Some(&p1)) = (bot_ring.get(t0), bot_ring.get(t1)) {
                            mesh.push_triangle([v_bot_c, p1, p0], f.topo.id)?;
                        }
                    }
                }
            }
            _ => {}
        }
    }
    Ok(())
}
