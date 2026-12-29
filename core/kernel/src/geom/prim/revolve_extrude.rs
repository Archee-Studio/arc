use std::f64::consts::PI;

use crate::geom::error::GeomError;
use crate::geom::math::{Transform3, Vec3};
use crate::geom::profile::{polygon_signed_area, usize_to_f64, usize_to_u32, Profile2};
use crate::geom::prim::solid_mesh::{triangulate_polygon_with_holes, SolidTriSurface};
use crate::geom::topo::TopoId;

const EPS: f64 = 1e-12;
const AREA_EPS: f64 = 1e-18;
const ANGLE_EPS: f64 = 1e-9;

pub fn revolve_profile(
    op_id: &str,
    profile: &Profile2,
    angle_rad: f64,
    radial_segs: usize,
    arc_segs: usize,
    pose: Transform3,
) -> Result<SolidTriSurface, GeomError> {
    let _ = TopoId::derive(op_id, "revolve.check", "0")?;
    if !profile.closed {
        return Err(GeomError::InvalidGeometry { detail: "revolve profile must be closed" });
    }
    let two_pi = 2.0 * PI;
    if !angle_rad.is_finite() || angle_rad <= ANGLE_EPS || angle_rad > two_pi + ANGLE_EPS {
        return Err(GeomError::InvalidAngle { name: "angle_rad", value: angle_rad });
    }
    let is_full = (angle_rad - two_pi).abs() <= ANGLE_EPS;
    let clamped_angle = if is_full { two_pi } else { angle_rad };
    let min_radial = if is_full { 3 } else { 1 };
    if radial_segs < min_radial {
        return Err(GeomError::InvalidSegmentCount { name: "radial_segs", value: radial_segs });
    }

    let mut pts = profile.sample_points(arc_segs)?;
    if polygon_signed_area(&pts) < 0.0 {
        pts.reverse();
    }
    for pt in &mut pts {
        if pt.0 < -EPS {
            return Err(GeomError::NegativeDimension { name: "profile_radius_m", value: pt.0 });
        }
        if pt.0 < 0.0 {
            pt.0 = 0.0;
        }
    }

    let ring_cols = if is_full { radial_segs } else { radial_segs + 1 };
    let n_prof = pts.len();
    let radial_f = usize_to_f64(radial_segs)?;
    let mut positions = Vec::with_capacity(n_prof * ring_cols);
    let mut row_indices: Vec<RowVerts> = Vec::with_capacity(n_prof);

    for &(r, z) in &pts {
        if r <= EPS {
            let idx = usize_to_u32(positions.len())?;
            positions.push(pose.apply_point(Vec3::new(0.0, 0.0, z)));
            row_indices.push(RowVerts::Pole(idx));
        } else {
            let start = positions.len();
            for j in 0..ring_cols {
                let theta = clamped_angle * (usize_to_f64(j)? / radial_f);
                let (s, c) = theta.sin_cos();
                positions.push(pose.apply_point(Vec3::new(r * c, r * s, z)));
            }
            row_indices.push(RowVerts::Ring(start));
        }
    }

    let mut triangles = Vec::new();
    let mut face_topos = Vec::new();
    for i in 0..n_prof {
        let i_next = (i + 1) % n_prof;
        let row_a = row_indices.get(i).copied().ok_or(GeomError::IndexOverflow)?;
        let row_b = row_indices.get(i_next).copied().ok_or(GeomError::IndexOverflow)?;
        let ring_topo = TopoId::derive(op_id, "revolve.ring", &format!("seg_{i}"))?;
        match (row_a, row_b) {
            (RowVerts::Pole(_), RowVerts::Pole(_)) => {}
            (RowVerts::Pole(pa), RowVerts::Ring(sb)) => {
                for j in 0..radial_segs {
                    let j1 = (j + 1) % ring_cols;
                    let b0 = usize_to_u32(sb + j)?;
                    let b1 = usize_to_u32(sb + j1)?;
                    triangles.push([pa, b1, b0]);
                    face_topos.push(ring_topo);
                }
            }
            (RowVerts::Ring(sa), RowVerts::Pole(pb)) => {
                for j in 0..radial_segs {
                    let j1 = (j + 1) % ring_cols;
                    let a0 = usize_to_u32(sa + j)?;
                    let a1 = usize_to_u32(sa + j1)?;
                    triangles.push([a0, a1, pb]);
                    face_topos.push(ring_topo);
                }
            }
            (RowVerts::Ring(sa), RowVerts::Ring(sb)) => {
                for j in 0..radial_segs {
                    let j1 = (j + 1) % ring_cols;
                    let a0 = usize_to_u32(sa + j)?;
                    let a1 = usize_to_u32(sa + j1)?;
                    let b0 = usize_to_u32(sb + j)?;
                    let b1 = usize_to_u32(sb + j1)?;
                    triangles.push([a0, a1, b1]);
                    face_topos.push(ring_topo);
                    triangles.push([a0, b1, b0]);
                    face_topos.push(ring_topo);
                }
            }
        }
    }

    if !is_full {
        let cap_tris = triangulate_polygon_with_holes(&pts, &[])?;
        let start_topo = TopoId::derive(op_id, "revolve.cap.start", "theta0")?;
        let end_topo = TopoId::derive(op_id, "revolve.cap.end", "theta1")?;
        for [ia, ib, ic] in cap_tris {
            let va0 = row_vertex(&row_indices, ia, 0)?;
            let vb0 = row_vertex(&row_indices, ib, 0)?;
            let vc0 = row_vertex(&row_indices, ic, 0)?;
            if va0 != vb0 && vb0 != vc0 && vc0 != va0 {
                triangles.push([va0, vb0, vc0]);
                face_topos.push(start_topo);
            }
            let va1 = row_vertex(&row_indices, ia, radial_segs)?;
            let vb1 = row_vertex(&row_indices, ib, radial_segs)?;
            let vc1 = row_vertex(&row_indices, ic, radial_segs)?;
            if va1 != vb1 && vb1 != vc1 && vc1 != va1 {
                triangles.push([va1, vc1, vb1]);
                face_topos.push(end_topo);
            }
        }
    }

    SolidTriSurface::build(positions, triangles, face_topos)
}

#[derive(Clone, Copy)]
enum RowVerts {
    Pole(u32),
    Ring(usize),
}

fn row_vertex(rows: &[RowVerts], prof_idx: usize, col: usize) -> Result<u32, GeomError> {
    match rows.get(prof_idx).copied().ok_or(GeomError::IndexOverflow)? {
        RowVerts::Pole(v) => Ok(v),
        RowVerts::Ring(start) => usize_to_u32(start + col),
    }
}

pub fn extrude_profile(
    op_id: &str,
    outer: &Profile2,
    holes: &[Profile2],
    height_m: f64,
    draft_rad: f64,
    arc_segs: usize,
    pose: Transform3,
) -> Result<SolidTriSurface, GeomError> {
    let _ = TopoId::derive(op_id, "extrude.check", "0")?;
    if !outer.closed {
        return Err(GeomError::InvalidGeometry { detail: "extrude outer profile must be closed" });
    }
    if !height_m.is_finite() || height_m <= 0.0 {
        return Err(GeomError::NonPositiveDimension { name: "height_m", value: height_m });
    }
    if !draft_rad.is_finite() || draft_rad.abs() >= 0.49 * PI {
        return Err(GeomError::InvalidAngle { name: "draft_rad", value: draft_rad });
    }

    let mut outer_pts = outer.sample_points(arc_segs)?;
    if polygon_signed_area(&outer_pts) < 0.0 {
        outer_pts.reverse();
    }
    let mut hole_loops: Vec<Vec<(f64, f64)>> = Vec::with_capacity(holes.len());
    for hole in holes {
        if !hole.closed {
            return Err(GeomError::InvalidGeometry { detail: "extrude hole profile must be closed" });
        }
        let mut h_pts = hole.sample_points(arc_segs)?;
        if polygon_signed_area(&h_pts) > 0.0 {
            h_pts.reverse();
        }
        hole_loops.push(h_pts);
    }

    let offset = height_m * draft_rad.tan();
    let outer_top = offset_loop_inward(&outer_pts, offset)?;
    if polygon_signed_area(&outer_top) <= AREA_EPS {
        return Err(GeomError::DegenerateProfile);
    }
    let mut hole_tops: Vec<Vec<(f64, f64)>> = Vec::with_capacity(hole_loops.len());
    for h in &hole_loops {
        let ht = offset_loop_inward(h, offset)?;
        if polygon_signed_area(&ht) >= -AREA_EPS {
            return Err(GeomError::DegenerateProfile);
        }
        hole_tops.push(ht);
    }

    let mut all_bot_2d: Vec<(f64, f64)> = Vec::new();
    let mut all_top_2d: Vec<(f64, f64)> = Vec::new();
    let mut loop_ranges: Vec<(usize, usize)> = Vec::with_capacity(1 + hole_loops.len());

    all_bot_2d.extend_from_slice(&outer_pts);
    all_top_2d.extend_from_slice(&outer_top);
    loop_ranges.push((0, outer_pts.len()));
    let mut cursor = outer_pts.len();
    for (h_bot, h_top) in hole_loops.iter().zip(hole_tops.iter()) {
        all_bot_2d.extend_from_slice(h_bot);
        all_top_2d.extend_from_slice(h_top);
        loop_ranges.push((cursor, h_bot.len()));
        cursor += h_bot.len();
    }

    let layer_len = all_bot_2d.len();
    let mut positions = Vec::with_capacity(2 * layer_len);
    for &(x, y) in &all_bot_2d {
        positions.push(pose.apply_point(Vec3::new(x, y, 0.0)));
    }
    for &(x, y) in &all_top_2d {
        positions.push(pose.apply_point(Vec3::new(x, y, height_m)));
    }

    let hole_slices: Vec<&[(f64, f64)]> = hole_loops.iter().map(Vec::as_slice).collect();
    let cap_tris = triangulate_polygon_with_holes(&outer_pts, &hole_slices)?;
    let bot_topo = TopoId::derive(op_id, "extrude.cap.bottom", "z0")?;
    let top_topo = TopoId::derive(op_id, "extrude.cap.top", "z1")?;

    let mut triangles = Vec::with_capacity(cap_tris.len() * 2 + layer_len * 2);
    let mut face_topos = Vec::with_capacity(cap_tris.len() * 2 + layer_len * 2);

    for [ia, ib, ic] in cap_tris {
        let ba = usize_to_u32(ia)?;
        let bb = usize_to_u32(ib)?;
        let bc = usize_to_u32(ic)?;
        triangles.push([ba, bc, bb]);
        face_topos.push(bot_topo);
        let ta = usize_to_u32(ia + layer_len)?;
        let tb = usize_to_u32(ib + layer_len)?;
        let tc = usize_to_u32(ic + layer_len)?;
        triangles.push([ta, tb, tc]);
        face_topos.push(top_topo);
    }

    for (loop_idx, &(start, len)) in loop_ranges.iter().enumerate() {
        let tag = if loop_idx == 0 {
            "extrude.side.outer".to_owned()
        } else {
            format!("extrude.side.hole_{}", loop_idx - 1)
        };
        for i in 0..len {
            let j = (i + 1) % len;
            let bi = usize_to_u32(start + i)?;
            let bj = usize_to_u32(start + j)?;
            let ti = usize_to_u32(start + i + layer_len)?;
            let tj = usize_to_u32(start + j + layer_len)?;
            let seg_topo = TopoId::derive(op_id, &tag, &format!("seg_{i}"))?;
            triangles.push([bi, bj, tj]);
            face_topos.push(seg_topo);
            triangles.push([bi, tj, ti]);
            face_topos.push(seg_topo);
        }
    }

    SolidTriSurface::build(positions, triangles, face_topos)
}

fn offset_loop_inward(pts: &[(f64, f64)], offset: f64) -> Result<Vec<(f64, f64)>, GeomError> {
    if offset.abs() <= EPS {
        return Ok(pts.to_vec());
    }
    let n = pts.len();
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let p_prev = pts.get((i + n - 1) % n).copied().ok_or(GeomError::IndexOverflow)?;
        let p_curr = pts.get(i).copied().ok_or(GeomError::IndexOverflow)?;
        let p_next = pts.get((i + 1) % n).copied().ok_or(GeomError::IndexOverflow)?;
        let n_prev = left_unit_normal(p_prev, p_curr)?;
        let n_next = left_unit_normal(p_curr, p_next)?;
        let mx = n_prev.0 + n_next.0;
        let my = n_prev.1 + n_next.1;
        let mlen = mx.hypot(my);
        let (dx, dy) = if mlen <= EPS {
            n_next
        } else {
            let ux = mx / mlen;
            let uy = my / mlen;
            let denom = (ux * n_next.0 + uy * n_next.1).max(0.25);
            let scale = (1.0 / denom).min(4.0);
            (ux * scale, uy * scale)
        };
        out.push((p_curr.0 + dx * offset, p_curr.1 + dy * offset));
    }
    Ok(out)
}

fn left_unit_normal(a: (f64, f64), b: (f64, f64)) -> Result<(f64, f64), GeomError> {
    let dx = b.0 - a.0;
    let dy = b.1 - a.1;
    let len = dx.hypot(dy);
    if !len.is_finite() || len <= EPS {
        return Err(GeomError::DegenerateProfile);
    }
    Ok((-dy / len, dx / len))
}
