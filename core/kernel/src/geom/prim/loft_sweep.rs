use std::collections::{BTreeMap, BTreeSet};

use crate::geom::error::GeomError;
use crate::geom::math::Vec3;
use crate::geom::prim::loft_frames::{
    align_loop_to_reference, compute_bishop_frames, compute_hermite_tangents, qef_inward_offset,
    resample_closed_loop, triangulate_ring_3d,
};
use crate::geom::prim::solid_mesh::{compute_signed_volume, triangulate_polygon_with_holes, SolidTriSurface};
use crate::geom::profile::{polygon_signed_area, u32_to_usize, usize_to_f64, usize_to_u32, Profile2};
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

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SweepOptions {
    pub twist_rad: f64,
    pub scale_end: f64,
    pub arc_segs: usize,
    pub closed_caps: bool,
}

impl Default for SweepOptions {
    fn default() -> Self {
        Self {
            twist_rad: 0.0,
            scale_end: 1.0,
            arc_segs: 8,
            closed_caps: true,
        }
    }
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
    let opts = SweepOptions { twist_rad, scale_end, arc_segs, closed_caps };
    sweep_profile_with_holes(op_id, profile, &[], path, opts)
}

pub fn sweep_profile_with_holes(
    op_id: &str,
    profile: &Profile2,
    holes: &[Profile2],
    path: &[Vec3],
    opts: SweepOptions,
) -> Result<SolidTriSurface, GeomError> {
    let SweepOptions { twist_rad, scale_end, arc_segs, closed_caps } = opts;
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

    let mut outer_pts = profile.sample_points(arc_segs)?;
    if polygon_signed_area(&outer_pts) < 0.0 {
        outer_pts.reverse();
    }
    let mut hole_loops: Vec<Vec<(f64, f64)>> = Vec::with_capacity(holes.len());
    for hole in holes {
        if !hole.closed {
            return Err(GeomError::InvalidGeometry { detail: "sweep hole profile must be closed" });
        }
        let mut h_pts = hole.sample_points(arc_segs)?;
        if polygon_signed_area(&h_pts) > 0.0 {
            h_pts.reverse();
        }
        hole_loops.push(h_pts);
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
    let mut all_loops: Vec<&[(f64, f64)]> = Vec::with_capacity(1 + hole_loops.len());
    all_loops.push(&outer_pts);
    for h in &hole_loops {
        all_loops.push(h);
    }

    let mut positions: Vec<Vec3> = Vec::new();
    let mut triangles: Vec<[u32; 3]> = Vec::new();
    let mut face_topos: Vec<TopoId> = Vec::new();
    let mut loop_bases: Vec<(usize, usize)> = Vec::with_capacity(all_loops.len());

    for (loop_idx, loop_pts) in all_loops.iter().enumerate() {
        let m = loop_pts.len();
        let base_vertex = positions.len();
        loop_bases.push((base_vertex, m));
        for i in 0..n_path {
            let origin = path.get(i).copied().ok_or(GeomError::IndexOverflow)?;
            let u_vec = frames.us.get(i).copied().ok_or(GeomError::IndexOverflow)?;
            let v_vec = frames.vs.get(i).copied().ok_or(GeomError::IndexOverflow)?;
            let s_norm = cum_len.get(i).copied().ok_or(GeomError::IndexOverflow)? / total_len;
            let twist = twist_rad * s_norm;
            let (st, ct) = twist.sin_cos();
            let scale = 1.0 + (scale_end - 1.0) * s_norm;
            for &(px, py) in *loop_pts {
                let lx = scale * (px * ct - py * st);
                let ly = scale * (px * st + py * ct);
                positions.push(origin + u_vec.scale(lx) + v_vec.scale(ly));
            }
        }
        let tag = if loop_idx == 0 {
            "sweep.skin".to_owned()
        } else {
            format!("sweep.hole_{}", loop_idx - 1)
        };
        stitch_ring_stack_at(
            &RingStackSpec {
                op_id,
                tag: &tag,
                prefix: "seg",
                base_vertex,
                n_rings: n_path,
                m,
            },
            &mut triangles,
            &mut face_topos,
        )?;
    }

    if closed_caps {
        let hole_slices: Vec<&[(f64, f64)]> = hole_loops.iter().map(Vec::as_slice).collect();
        let cap_tris = triangulate_polygon_with_holes(&outer_pts, &hole_slices)?;
        let mut start_map: Vec<u32> = Vec::new();
        let mut end_map: Vec<u32> = Vec::new();
        for &(base, m) in &loop_bases {
            let end_base = base + (n_path - 1) * m;
            for j in 0..m {
                start_map.push(usize_to_u32(base + j)?);
                end_map.push(usize_to_u32(end_base + j)?);
            }
        }
        let start_topo = TopoId::derive(op_id, "sweep.cap.start", "s0")?;
        let end_topo = TopoId::derive(op_id, "sweep.cap.end", "s1")?;
        for [ia, ib, ic] in cap_tris {
            let sa = start_map.get(ia).copied().ok_or(GeomError::IndexOverflow)?;
            let sb = start_map.get(ib).copied().ok_or(GeomError::IndexOverflow)?;
            let sc = start_map.get(ic).copied().ok_or(GeomError::IndexOverflow)?;
            triangles.push([sa, sc, sb]);
            face_topos.push(start_topo);
            let ea = end_map.get(ia).copied().ok_or(GeomError::IndexOverflow)?;
            let eb = end_map.get(ib).copied().ok_or(GeomError::IndexOverflow)?;
            let ec = end_map.get(ic).copied().ok_or(GeomError::IndexOverflow)?;
            triangles.push([ea, eb, ec]);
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

pub fn shell_solid(
    op_id: &str,
    solid: &SolidTriSurface,
    thickness: f64,
    open_face_topos: &[TopoId],
) -> Result<SolidTriSurface, GeomError> {
    let _ = TopoId::derive(op_id, "shell.check", "0")?;
    if !solid.watertight {
        return Err(GeomError::InvalidGeometry { detail: "shell input solid must be watertight" });
    }
    if !thickness.is_finite() || thickness <= 0.0 {
        return Err(GeomError::NonPositiveDimension { name: "thickness", value: thickness });
    }

    let orig_vol = compute_signed_volume(&solid.positions, &solid.triangles)?;
    let flip_input = orig_vol < 0.0;
    let outer_vol = orig_vol.abs();
    if outer_vol <= EPS {
        return Err(GeomError::InvalidGeometry { detail: "shell input solid has zero volume" });
    }

    let open_set: BTreeSet<TopoId> = open_face_topos.iter().copied().collect();
    let mut kept_tris: Vec<[u32; 3]> = Vec::with_capacity(solid.triangles.len());
    let mut kept_topos: Vec<TopoId> = Vec::with_capacity(solid.triangles.len());
    for (tri, &topo) in solid.triangles.iter().zip(&solid.face_topos) {
        if open_set.contains(&topo) {
            continue;
        }
        let oriented = if flip_input { [tri[0], tri[2], tri[1]] } else { *tri };
        kept_tris.push(oriented);
        kept_topos.push(topo);
    }
    if kept_tris.is_empty() {
        return Err(GeomError::InvalidGeometry { detail: "all faces removed by shell opening" });
    }

    let mut vert_normals: Vec<Vec<Vec3>> = vec![Vec::new(); solid.positions.len()];
    let mut edge_set: BTreeSet<(u32, u32)> = BTreeSet::new();
    let mut used_verts: BTreeMap<u32, usize> = BTreeMap::new();

    for tri in &kept_tris {
        let [a, b, c] = *tri;
        let pa = solid.positions.get(u32_to_usize(a)?).copied().ok_or(GeomError::IndexOverflow)?;
        let pb = solid.positions.get(u32_to_usize(b)?).copied().ok_or(GeomError::IndexOverflow)?;
        let pc = solid.positions.get(u32_to_usize(c)?).copied().ok_or(GeomError::IndexOverflow)?;
        let raw_n = (pb - pa).cross(pc - pa);
        if let Ok(unit_n) = raw_n.try_normalize() {
            for &vi in tri {
                if let Some(list) = vert_normals.get_mut(u32_to_usize(vi)?) {
                    list.push(unit_n);
                }
            }
        }
        for (u, v) in [(a, b), (b, c), (c, a)] {
            let _ = edge_set.insert((u, v));
        }
    }

    let mut outer_positions: Vec<Vec3> = Vec::new();
    let mut inner_positions: Vec<Vec3> = Vec::new();
    for tri in &kept_tris {
        for &vi in tri {
            if let std::collections::btree_map::Entry::Vacant(slot) = used_verts.entry(vi) {
                let ui = u32_to_usize(vi)?;
                let pos = solid.positions.get(ui).copied().ok_or(GeomError::IndexOverflow)?;
                let ns = vert_normals.get(ui).map(Vec::as_slice).unwrap_or(&[]);
                let offset = qef_inward_offset(ns, thickness);
                let new_idx = outer_positions.len();
                outer_positions.push(pos);
                inner_positions.push(pos + offset);
                let _ = slot.insert(new_idx);
            }
        }
    }

    let n_kept_verts = outer_positions.len();
    let mut positions = Vec::with_capacity(n_kept_verts * 2);
    positions.extend(outer_positions);
    positions.extend(inner_positions);

    let map_outer = |v: u32| -> Result<u32, GeomError> {
        let idx = used_verts.get(&v).copied().ok_or(GeomError::IndexOverflow)?;
        usize_to_u32(idx)
    };
    let map_inner = |v: u32| -> Result<u32, GeomError> {
        let idx = used_verts.get(&v).copied().ok_or(GeomError::IndexOverflow)?;
        usize_to_u32(idx + n_kept_verts)
    };

    let mut triangles = Vec::with_capacity(kept_tris.len() * 2 + 16);
    let mut face_topos = Vec::with_capacity(kept_tris.len() * 2 + 16);

    for (tri, &topo) in kept_tris.iter().zip(&kept_topos) {
        let [a, b, c] = *tri;
        let oa = map_outer(a)?;
        let ob = map_outer(b)?;
        let oc = map_outer(c)?;
        triangles.push([oa, ob, oc]);
        face_topos.push(topo);

        let ia = map_inner(a)?;
        let ib = map_inner(b)?;
        let ic = map_inner(c)?;
        let inner_topo = TopoId::derive(op_id, "shell.inner", &topo.to_hex())?;
        triangles.push([ia, ic, ib]);
        face_topos.push(inner_topo);
    }

    let rim_topo = TopoId::derive(op_id, "shell.rim", "edge")?;
    for &(u, v) in &edge_set {
        if edge_set.contains(&(v, u)) {
            continue;
        }
        let ou = map_outer(u)?;
        let ov = map_outer(v)?;
        let iu = map_inner(u)?;
        let iv = map_inner(v)?;
        triangles.push([ov, ou, iu]);
        face_topos.push(rim_topo);
        triangles.push([ov, iu, iv]);
        face_topos.push(rim_topo);
    }

    let result = SolidTriSurface::build(positions, triangles, face_topos)?;
    if !result.watertight {
        return Err(GeomError::InvalidGeometry { detail: "shelled solid is not watertight" });
    }
    let inner_check = compute_signed_volume(&result.positions, &result.triangles)?;
    if inner_check <= EPS || inner_check >= outer_vol {
        return Err(GeomError::InvalidGeometry {
            detail: "shell thickness collapses or inverts solid volume",
        });
    }
    Ok(result)
}

struct RingStackSpec<'a> {
    op_id: &'a str,
    tag: &'a str,
    prefix: &'a str,
    base_vertex: usize,
    n_rings: usize,
    m: usize,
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
    stitch_ring_stack_at(
        &RingStackSpec { op_id, tag, prefix, base_vertex: 0, n_rings, m },
        triangles,
        face_topos,
    )
}

fn stitch_ring_stack_at(
    spec: &RingStackSpec<'_>,
    triangles: &mut Vec<[u32; 3]>,
    face_topos: &mut Vec<TopoId>,
) -> Result<(), GeomError> {
    for r in 0..(spec.n_rings - 1) {
        let base_a = spec.base_vertex + r * spec.m;
        let base_b = spec.base_vertex + (r + 1) * spec.m;
        let seg_topo = TopoId::derive(spec.op_id, spec.tag, &format!("{}_{r}", spec.prefix))?;
        for j in 0..spec.m {
            let j1 = (j + 1) % spec.m;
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
