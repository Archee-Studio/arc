use crate::geom::error::GeomError;
use crate::geom::prim::loft_frames::{
    align_loop_to_reference, compute_bishop_frames, compute_hermite_tangents, resample_closed_loop,
    triangulate_ring_3d,
};
use crate::geom::math::Vec3;
use crate::geom::profile::{polygon_signed_area, usize_to_f64, usize_to_u32, Profile2};
use crate::geom::prim::solid_mesh::{compute_signed_volume, triangulate_polygon_with_holes, SolidTriSurface};
use crate::geom::topo::TopoId;

const EPS: f64 = 1e-12;

#[derive(Debug, Clone, PartialEq)]
pub struct LoftSection {
    pub points_3d: Vec<Vec3>,
}

impl LoftSection {
    #[must_use]
    pub const fn new(points_3d: Vec<Vec3>) -> Self {
        Self { points_3d }
    }
}

pub fn loft_sections(
    op_id: &str,
    sections: &[LoftSection],
    axial_steps_per_span: usize,
    smooth: bool,
    closed_caps: bool,
) -> Result<SolidTriSurface, GeomError> {
    let _ = TopoId::derive(op_id, "loft.check", "0")?;
    if sections.len() < 2 {
        return Err(GeomError::InsufficientSections { count: sections.len() });
    }
    if axial_steps_per_span == 0 {
        return Err(GeomError::InvalidSegmentCount {
            name: "axial_steps_per_span",
            value: axial_steps_per_span,
        });
    }

    let mut max_len = 0_usize;
    let mut uniform = true;
    let first_len = sections.first().ok_or(GeomError::IndexOverflow)?.points_3d.len();
    for sec in sections {
        if sec.points_3d.len() < 3 {
            return Err(GeomError::DegenerateProfile);
        }
        for p in &sec.points_3d {
            if !p.is_finite() {
                return Err(GeomError::NonFiniteValue);
            }
        }
        if sec.points_3d.len() != first_len {
            uniform = false;
        }
        max_len = max_len.max(sec.points_3d.len());
    }

    let m = if uniform { first_len } else { max_len.max(16) };
    let mut resampled: Vec<Vec<Vec3>> = Vec::with_capacity(sections.len());
    for sec in sections {
        if uniform && sec.points_3d.len() == m {
            resampled.push(sec.points_3d.clone());
        } else {
            resampled.push(resample_closed_loop(&sec.points_3d, m)?);
        }
    }

    for s in 1..resampled.len() {
        let prev = resampled.get(s - 1).ok_or(GeomError::IndexOverflow)?.clone();
        if let Some(curr) = resampled.get_mut(s) {
            align_loop_to_reference(curr, &prev);
        }
    }

    let n_sec = resampled.len();
    let tangents = if smooth && n_sec >= 3 {
        compute_hermite_tangents(&resampled)?
    } else {
        Vec::new()
    };

    let mut rings: Vec<Vec<Vec3>> = Vec::with_capacity((n_sec - 1) * axial_steps_per_span + 1);
    let steps_f = usize_to_f64(axial_steps_per_span)?;
    for s in 0..(n_sec - 1) {
        let p0 = resampled.get(s).ok_or(GeomError::IndexOverflow)?;
        let p1 = resampled.get(s + 1).ok_or(GeomError::IndexOverflow)?;
        let end_step = if s + 2 == n_sec { axial_steps_per_span + 1 } else { axial_steps_per_span };
        for k in 0..end_step {
            let t = usize_to_f64(k)? / steps_f;
            let mut ring = Vec::with_capacity(m);
            if smooth && n_sec >= 3 {
                let m0 = tangents.get(s).ok_or(GeomError::IndexOverflow)?;
                let m1 = tangents.get(s + 1).ok_or(GeomError::IndexOverflow)?;
                let t2 = t * t;
                let t3 = t2 * t;
                let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
                let h10 = t3 - 2.0 * t2 + t;
                let h01 = -2.0 * t3 + 3.0 * t2;
                let h11 = t3 - t2;
                for j in 0..m {
                    let a = p0.get(j).copied().ok_or(GeomError::IndexOverflow)?;
                    let b = p1.get(j).copied().ok_or(GeomError::IndexOverflow)?;
                    let ta = m0.get(j).copied().ok_or(GeomError::IndexOverflow)?;
                    let tb = m1.get(j).copied().ok_or(GeomError::IndexOverflow)?;
                    ring.push(a.scale(h00) + ta.scale(h10) + b.scale(h01) + tb.scale(h11));
                }
            } else {
                for j in 0..m {
                    let a = p0.get(j).copied().ok_or(GeomError::IndexOverflow)?;
                    let b = p1.get(j).copied().ok_or(GeomError::IndexOverflow)?;
                    ring.push(a.scale(1.0 - t) + b.scale(t));
                }
            }
            rings.push(ring);
        }
    }

    let mut positions = Vec::with_capacity(rings.len() * m);
    for ring in &rings {
        positions.extend_from_slice(ring);
    }

    let mut triangles = Vec::new();
    let mut face_topos = Vec::new();
    let n_rings = rings.len();
    stitch_ring_stack(op_id, "loft.skin", "ring", n_rings, m, &mut triangles, &mut face_topos)?;

    if closed_caps {
        let first_ring = rings.first().ok_or(GeomError::IndexOverflow)?;
        let last_ring = rings.last().ok_or(GeomError::IndexOverflow)?;
        let start_tris = triangulate_ring_3d(first_ring)?;
        let end_tris = triangulate_ring_3d(last_ring)?;
        let start_topo = TopoId::derive(op_id, "loft.cap.start", "s0")?;
        let end_topo = TopoId::derive(op_id, "loft.cap.end", "s1")?;
        let end_base = (n_rings - 1) * m;

        for [ia, ib, ic] in start_tris {
            triangles.push([usize_to_u32(ia)?, usize_to_u32(ic)?, usize_to_u32(ib)?]);
            face_topos.push(start_topo);
        }
        for [ia, ib, ic] in end_tris {
            triangles.push([
                usize_to_u32(end_base + ia)?,
                usize_to_u32(end_base + ib)?,
                usize_to_u32(end_base + ic)?,
            ]);
            face_topos.push(end_topo);
        }

        if compute_signed_volume(&positions, &triangles)? < 0.0 {
            for tri in &mut triangles {
                tri.swap(1, 2);
            }
        }
    }

    SolidTriSurface::build(positions, triangles, face_topos)
}

pub fn sweep_profile(
    op_id: &str,
    profile: &Profile2,
    path: &[Vec3],
    twist_rad: f64,
    scale_end: f64,
    arc_segs: usize,
    closed_caps: bool,
) -> Result<SolidTriSurface, GeomError> {
    let _ = TopoId::derive(op_id, "sweep.check", "0")?;
    if !profile.closed {
        return Err(GeomError::InvalidGeometry { detail: "sweep profile must be closed" });
    }
    if path.len() < 2 {
        return Err(GeomError::InsufficientPathPoints { count: path.len() });
    }
    if !twist_rad.is_finite() {
        return Err(GeomError::InvalidAngle { name: "twist_rad", value: twist_rad });
    }
    if !scale_end.is_finite() || scale_end <= 0.0 {
        return Err(GeomError::NonPositiveDimension { name: "scale_end", value: scale_end });
    }
    for p in path {
        if !p.is_finite() {
            return Err(GeomError::NonFiniteValue);
        }
    }

    let mut pts = profile.sample_points(arc_segs)?;
    if polygon_signed_area(&pts) < 0.0 {
        pts.reverse();
    }

    let n_path = path.len();
    let mut cum_len = Vec::with_capacity(n_path);
    cum_len.push(0.0_f64);
    for i in 1..n_path {
        let prev = path.get(i - 1).copied().ok_or(GeomError::IndexOverflow)?;
        let curr = path.get(i).copied().ok_or(GeomError::IndexOverflow)?;
        let d = prev.distance(curr);
        if !d.is_finite() || d <= EPS {
            return Err(GeomError::InvalidGeometry { detail: "sweep path contains duplicate points" });
        }
        let last = cum_len.last().copied().ok_or(GeomError::IndexOverflow)?;
        cum_len.push(last + d);
    }
    let total_len = cum_len.last().copied().ok_or(GeomError::IndexOverflow)?;
    if total_len <= EPS {
        return Err(GeomError::InvalidGeometry { detail: "sweep path has zero length" });
    }

    let frames = compute_bishop_frames(path)?;
    let m = pts.len();
    let mut positions = Vec::with_capacity(n_path * m);

    for i in 0..n_path {
        let origin = path.get(i).copied().ok_or(GeomError::IndexOverflow)?;
        let u_vec = frames.us.get(i).copied().ok_or(GeomError::IndexOverflow)?;
        let v_vec = frames.vs.get(i).copied().ok_or(GeomError::IndexOverflow)?;
        let s_norm = cum_len.get(i).copied().ok_or(GeomError::IndexOverflow)? / total_len;
        let twist = twist_rad * s_norm;
        let (st, ct) = twist.sin_cos();
        let scale = 1.0 + (scale_end - 1.0) * s_norm;
        for &(px, py) in &pts {
            let lx = scale * (px * ct - py * st);
            let ly = scale * (px * st + py * ct);
            positions.push(origin + u_vec.scale(lx) + v_vec.scale(ly));
        }
    }

    let mut triangles = Vec::new();
    let mut face_topos = Vec::new();
    stitch_ring_stack(op_id, "sweep.skin", "seg", n_path, m, &mut triangles, &mut face_topos)?;

    if closed_caps {
        let cap_tris = triangulate_polygon_with_holes(&pts, &[])?;
        let start_topo = TopoId::derive(op_id, "sweep.cap.start", "s0")?;
        let end_topo = TopoId::derive(op_id, "sweep.cap.end", "s1")?;
        let end_base = (n_path - 1) * m;
        for [ia, ib, ic] in cap_tris {
            triangles.push([usize_to_u32(ia)?, usize_to_u32(ic)?, usize_to_u32(ib)?]);
            face_topos.push(start_topo);
            triangles.push([
                usize_to_u32(end_base + ia)?,
                usize_to_u32(end_base + ib)?,
                usize_to_u32(end_base + ic)?,
            ]);
            face_topos.push(end_topo);
        }
    }

    SolidTriSurface::build(positions, triangles, face_topos)
}

fn stitch_ring_stack(
    op_id: &str,
    tag: &str,
    prefix: &str,
    n_rings: usize,
    m: usize,
    triangles: &mut Vec<[u32; 3]>,
    face_topos: &mut Vec<TopoId>,
) -> Result<(), GeomError> {
    for r in 0..(n_rings - 1) {
        let base_a = r * m;
        let base_b = (r + 1) * m;
        let seg_topo = TopoId::derive(op_id, tag, &format!("{prefix}_{r}"))?;
        for j in 0..m {
            let j1 = (j + 1) % m;
            let a0 = usize_to_u32(base_a + j)?;
            let a1 = usize_to_u32(base_a + j1)?;
            let b0 = usize_to_u32(base_b + j)?;
            let b1 = usize_to_u32(base_b + j1)?;
            triangles.push([a0, a1, b1]);
            face_topos.push(seg_topo);
            triangles.push([a0, b1, b0]);
            face_topos.push(seg_topo);
        }
    }
    Ok(())
}
