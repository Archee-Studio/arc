use std::f64::consts::PI;

use arc_kernel::geom::{
    polygon_signed_area, segments_intersect, triangulate_polygon_with_holes, GeomError, Profile2,
    SolidTriSurface, TopoId, Vec3,
};

fn usize_to_f64(n: usize) -> Result<f64, GeomError> {
    u32::try_from(n).ok().map(f64::from).ok_or(GeomError::IndexOverflow)
}

fn usize_to_u32(n: usize) -> Result<u32, GeomError> {
    u32::try_from(n).ok().ok_or(GeomError::IndexOverflow)
}

const EPS: f64 = 1e-12;
const AREA_EPS: f64 = 1e-18;
const MAX_DRAFT_DEG: f64 = 89.0;
const DRAFT_ARC_SEGS: usize = 12;
const BEND_ARC_SEGS: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SheetMetalSpec {
    pub thickness_m: f64,
    pub inner_radius_m: f64,
    pub k_factor: f64,
}

impl SheetMetalSpec {
    pub fn validate(&self) -> Result<(), GeomError> {
        validate_sheet_params(self.thickness_m, self.inner_radius_m, self.k_factor)
    }

    pub fn bend_allowance(&self, angle_rad: f64) -> Result<f64, GeomError> {
        bend_allowance(self.thickness_m, self.inner_radius_m, angle_rad, self.k_factor)
    }

    pub fn bend_deduction(&self, angle_rad: f64) -> Result<f64, GeomError> {
        bend_deduction(self.thickness_m, self.inner_radius_m, angle_rad, self.k_factor)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BendFlange {
    pub angle_rad: f64,
    pub inner_radius_m: f64,
    pub allowance_m: f64,
    pub deduction_m: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FlangeLeg {
    pub length_m: f64,
    pub bend_angle_rad: f64,
    pub inner_radius_m: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BendLine {
    pub station_m: f64,
    pub angle_rad: f64,
    pub inner_radius_m: f64,
    pub allowance_m: f64,
    pub deduction_m: f64,
    pub relief_width_m: f64,
    pub relief_depth_m: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FlatPattern {
    pub flat_length_m: f64,
    pub total_allowance_m: f64,
    pub total_deduction_m: f64,
    pub bend_lines: Vec<BendLine>,
}

pub fn extrude_profile_drafted(
    profile: &Profile2,
    depth: f64,
    draft_deg: f64,
    outward: bool,
) -> Result<SolidTriSurface, GeomError> {
    if !profile.closed {
        return Err(GeomError::InvalidGeometry { detail: "drafted extrude profile must be closed" });
    }
    if !depth.is_finite() || depth <= 0.0 {
        return Err(GeomError::NonPositiveDimension { name: "depth", value: depth });
    }
    if !draft_deg.is_finite() || draft_deg < 0.0 || draft_deg >= MAX_DRAFT_DEG {
        return Err(GeomError::InvalidAngle { name: "draft_deg", value: draft_deg });
    }

    let mut bot_pts = profile.sample_points(DRAFT_ARC_SEGS)?;
    if polygon_signed_area(&bot_pts) < 0.0 {
        bot_pts.reverse();
    }
    let bot_area = polygon_signed_area(&bot_pts);
    if bot_area <= AREA_EPS {
        return Err(GeomError::DegenerateProfile);
    }

    let raw_offset = depth * draft_deg.to_radians().tan();
    let signed_offset = if outward { -raw_offset } else { raw_offset };
    let top_pts = if raw_offset <= EPS {
        bot_pts.clone()
    } else {
        let candidate = offset_loop_mitered(&bot_pts, signed_offset)?;
        validate_offset_loop(&bot_pts, &candidate, outward, bot_area)?;
        candidate
    };

    let n = bot_pts.len();
    let mut positions = Vec::with_capacity(2 * n);
    for &(x, y) in &bot_pts {
        positions.push(Vec3::new(x, y, 0.0));
    }
    for &(x, y) in &top_pts {
        positions.push(Vec3::new(x, y, depth));
    }

    let bot_tris = triangulate_polygon_with_holes(&bot_pts, &[])?;
    let top_tris = triangulate_polygon_with_holes(&top_pts, &[])?;
    let bot_topo = TopoId::derive("op.draft_extrude", "cap.bottom", "z0")?;
    let top_topo = TopoId::derive("op.draft_extrude", "cap.top", "z1")?;

    let mut triangles = Vec::with_capacity(bot_tris.len() + top_tris.len() + 2 * n);
    let mut face_topos = Vec::with_capacity(bot_tris.len() + top_tris.len() + 2 * n);

    for [a, b, c] in bot_tris {
        triangles.push([usize_to_u32(a)?, usize_to_u32(c)?, usize_to_u32(b)?]);
        face_topos.push(bot_topo);
    }
    for [a, b, c] in top_tris {
        triangles.push([usize_to_u32(a + n)?, usize_to_u32(b + n)?, usize_to_u32(c + n)?]);
        face_topos.push(top_topo);
    }
    for i in 0..n {
        let j = (i + 1) % n;
        let bi = usize_to_u32(i)?;
        let bj = usize_to_u32(j)?;
        let ti = usize_to_u32(i + n)?;
        let tj = usize_to_u32(j + n)?;
        let seg_topo = TopoId::derive("op.draft_extrude", "side", &format!("seg_{i}"))?;
        triangles.push([bi, bj, tj]);
        face_topos.push(seg_topo);
        triangles.push([bi, tj, ti]);
        face_topos.push(seg_topo);
    }

    SolidTriSurface::build(positions, triangles, face_topos)
}

fn offset_loop_mitered(pts: &[(f64, f64)], offset: f64) -> Result<Vec<(f64, f64)>, GeomError> {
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
            let denom = ux * n_next.0 + uy * n_next.1;
            if denom.abs() <= 0.1 {
                return Err(GeomError::DegenerateProfile);
            }
            let scale = 1.0 / denom;
            (ux * scale, uy * scale)
        };
        let next_pt = (p_curr.0 + dx * offset, p_curr.1 + dy * offset);
        if !next_pt.0.is_finite() || !next_pt.1.is_finite() {
            return Err(GeomError::NonFiniteValue);
        }
        out.push(next_pt);
    }
    Ok(out)
}

fn validate_offset_loop(
    orig: &[(f64, f64)],
    offset: &[(f64, f64)],
    outward: bool,
    orig_area: f64,
) -> Result<(), GeomError> {
    let n = orig.len();
    for i in 0..n {
        let j = (i + 1) % n;
        let oa = orig.get(i).copied().ok_or(GeomError::IndexOverflow)?;
        let ob = orig.get(j).copied().ok_or(GeomError::IndexOverflow)?;
        let fa = offset.get(i).copied().ok_or(GeomError::IndexOverflow)?;
        let fb = offset.get(j).copied().ok_or(GeomError::IndexOverflow)?;
        let od = (ob.0 - oa.0, ob.1 - oa.1);
        let fd = (fb.0 - fa.0, fb.1 - fa.1);
        if od.0 * fd.0 + od.1 * fd.1 <= EPS {
            return Err(GeomError::DegenerateProfile);
        }
    }
    if loop_self_intersects(offset) {
        return Err(GeomError::DegenerateProfile);
    }
    let off_area = polygon_signed_area(offset);
    if off_area <= AREA_EPS {
        return Err(GeomError::DegenerateProfile);
    }
    if !outward && off_area >= orig_area {
        return Err(GeomError::DegenerateProfile);
    }
    if outward && off_area <= orig_area {
        return Err(GeomError::DegenerateProfile);
    }
    Ok(())
}

fn loop_self_intersects(pts: &[(f64, f64)]) -> bool {
    let n = pts.len();
    for i in 0..n {
        let i_next = (i + 1) % n;
        let (Some(&a1), Some(&a2)) = (pts.get(i), pts.get(i_next)) else {
            return true;
        };
        for j in (i + 1)..n {
            if j == i || j == i_next || (j + 1) % n == i {
                continue;
            }
            let j_next = (j + 1) % n;
            let (Some(&b1), Some(&b2)) = (pts.get(j), pts.get(j_next)) else {
                return true;
            };
            if segments_intersect(a1, a2, b1, b2) {
                return true;
            }
        }
    }
    false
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

fn validate_sheet_params(thickness_m: f64, inner_radius_m: f64, k_factor: f64) -> Result<(), GeomError> {
    if !thickness_m.is_finite() || thickness_m <= 0.0 {
        return Err(GeomError::NonPositiveDimension { name: "thickness_m", value: thickness_m });
    }
    if !k_factor.is_finite() || k_factor <= 0.0 || k_factor >= 1.0 {
        return Err(GeomError::InvalidGeometry { detail: "k_factor must be strictly between 0 and 1" });
    }
    if !inner_radius_m.is_finite() || inner_radius_m < 0.5 * thickness_m - EPS {
        return Err(GeomError::InvalidGeometry { detail: "inner_radius_m violates minimum bend radius (0.5 * thickness_m)" });
    }
    Ok(())
}

pub fn bend_allowance(
    thickness_m: f64,
    inner_radius_m: f64,
    angle_rad: f64,
    k_factor: f64,
) -> Result<f64, GeomError> {
    validate_sheet_params(thickness_m, inner_radius_m, k_factor)?;
    if !angle_rad.is_finite() || angle_rad <= 0.0 || angle_rad >= PI {
        return Err(GeomError::InvalidAngle { name: "angle_rad", value: angle_rad });
    }
    Ok(angle_rad * (inner_radius_m + k_factor * thickness_m))
}

pub fn bend_deduction(
    thickness_m: f64,
    inner_radius_m: f64,
    angle_rad: f64,
    k_factor: f64,
) -> Result<f64, GeomError> {
    let ba = bend_allowance(thickness_m, inner_radius_m, angle_rad, k_factor)?;
    let ossb = (inner_radius_m + thickness_m) * (0.5 * angle_rad).tan();
    Ok(2.0 * ossb - ba)
}

pub fn unfold_flange_chain(
    thickness_m: f64,
    k_factor: f64,
    legs: &[FlangeLeg],
) -> Result<FlatPattern, GeomError> {
    if !thickness_m.is_finite() || thickness_m <= 0.0 {
        return Err(GeomError::NonPositiveDimension { name: "thickness_m", value: thickness_m });
    }
    if !k_factor.is_finite() || k_factor <= 0.0 || k_factor >= 1.0 {
        return Err(GeomError::InvalidGeometry { detail: "k_factor must be strictly between 0 and 1" });
    }
    if legs.is_empty() {
        return Err(GeomError::InvalidGeometry { detail: "flange chain must have at least one leg" });
    }
    let last_idx = legs.len() - 1;
    let mut station = 0.0_f64;
    let mut total_ba = 0.0_f64;
    let mut total_bd = 0.0_f64;
    let mut prev_ossb = 0.0_f64;
    let mut bend_lines = Vec::with_capacity(last_idx);

    for (i, leg) in legs.iter().enumerate() {
        if !leg.length_m.is_finite() || leg.length_m <= 0.0 {
            return Err(GeomError::NonPositiveDimension { name: "leg.length_m", value: leg.length_m });
        }
        if i == last_idx {
            if leg.bend_angle_rad.abs() > EPS {
                return Err(GeomError::InvalidAngle { name: "final bend_angle_rad", value: leg.bend_angle_rad });
            }
            let flat_seg = leg.length_m - prev_ossb;
            if flat_seg < -EPS {
                return Err(GeomError::InvalidGeometry { detail: "flange leg shorter than bend setback" });
            }
            station += flat_seg.max(0.0);
        } else {
            let ba = bend_allowance(thickness_m, leg.inner_radius_m, leg.bend_angle_rad, k_factor)?;
            let bd = bend_deduction(thickness_m, leg.inner_radius_m, leg.bend_angle_rad, k_factor)?;
            let next_ossb = (leg.inner_radius_m + thickness_m) * (0.5 * leg.bend_angle_rad).tan();
            let flat_seg = leg.length_m - prev_ossb - next_ossb;
            if flat_seg < -EPS {
                return Err(GeomError::InvalidGeometry { detail: "flange leg shorter than adjacent bend setbacks" });
            }
            let seg = flat_seg.max(0.0);
            let bend_station = station + seg + 0.5 * ba;
            bend_lines.push(BendLine {
                station_m: bend_station,
                angle_rad: leg.bend_angle_rad,
                inner_radius_m: leg.inner_radius_m,
                allowance_m: ba,
                deduction_m: bd,
                relief_width_m: thickness_m,
                relief_depth_m: leg.inner_radius_m + thickness_m,
            });
            station += seg + ba;
            total_ba += ba;
            total_bd += bd;
            prev_ossb = next_ossb;
        }
    }

    Ok(FlatPattern {
        flat_length_m: station,
        total_allowance_m: total_ba,
        total_deduction_m: total_bd,
        bend_lines,
    })
}

pub fn build_single_bend_mesh(
    thickness_m: f64,
    width_m: f64,
    leg_a_m: f64,
    leg_b_m: f64,
    inner_radius_m: f64,
) -> Result<SolidTriSurface, GeomError> {
    if !thickness_m.is_finite() || thickness_m <= 0.0 {
        return Err(GeomError::NonPositiveDimension { name: "thickness_m", value: thickness_m });
    }
    if !width_m.is_finite() || width_m <= 0.0 {
        return Err(GeomError::NonPositiveDimension { name: "width_m", value: width_m });
    }
    if !inner_radius_m.is_finite() || inner_radius_m < 0.5 * thickness_m - EPS {
        return Err(GeomError::InvalidGeometry { detail: "inner_radius_m violates minimum bend radius (0.5 * thickness_m)" });
    }
    let outer_r = inner_radius_m + thickness_m;
    if !leg_a_m.is_finite() || leg_a_m <= outer_r + EPS {
        return Err(GeomError::NonPositiveDimension { name: "leg_a_m", value: leg_a_m });
    }
    if !leg_b_m.is_finite() || leg_b_m <= outer_r + EPS {
        return Err(GeomError::NonPositiveDimension { name: "leg_b_m", value: leg_b_m });
    }

    let mut sec: Vec<(f64, f64)> = Vec::with_capacity(2 * BEND_ARC_SEGS + 6);
    sec.push((leg_a_m, 0.0));
    let segs_f = usize_to_f64(BEND_ARC_SEGS)?;
    for k in 0..=BEND_ARC_SEGS {
        let theta = -0.5 * PI - 0.5 * PI * (usize_to_f64(k)? / segs_f);
        let (s, c) = theta.sin_cos();
        sec.push((outer_r + outer_r * c, outer_r + outer_r * s));
    }
    sec.push((0.0, leg_b_m));
    sec.push((thickness_m, leg_b_m));
    for k in 0..=BEND_ARC_SEGS {
        let theta = -PI + 0.5 * PI * (usize_to_f64(k)? / segs_f);
        let (s, c) = theta.sin_cos();
        sec.push((outer_r + inner_radius_m * c, outer_r + inner_radius_m * s));
    }
    sec.push((leg_a_m, thickness_m));

    if polygon_signed_area(&sec) < 0.0 {
        sec.reverse();
    }

    let n = sec.len();
    let mut positions = Vec::with_capacity(2 * n);
    for &(x, z) in &sec {
        positions.push(Vec3::new(x, 0.0, z));
    }
    for &(x, z) in &sec {
        positions.push(Vec3::new(x, width_m, z));
    }

    let cap_tris = triangulate_polygon_with_holes(&sec, &[])?;
    let cap0_topo = TopoId::derive("op.l_bracket", "cap.y0", "0")?;
    let cap1_topo = TopoId::derive("op.l_bracket", "cap.y1", "1")?;
    let mut triangles = Vec::with_capacity(cap_tris.len() * 2 + 2 * n);
    let mut face_topos = Vec::with_capacity(cap_tris.len() * 2 + 2 * n);

    for [a, b, c] in cap_tris {
        triangles.push([usize_to_u32(a)?, usize_to_u32(b)?, usize_to_u32(c)?]);
        face_topos.push(cap0_topo);
        triangles.push([usize_to_u32(a + n)?, usize_to_u32(c + n)?, usize_to_u32(b + n)?]);
        face_topos.push(cap1_topo);
    }
    for i in 0..n {
        let j = (i + 1) % n;
        let a0 = usize_to_u32(i)?;
        let b0 = usize_to_u32(j)?;
        let a1 = usize_to_u32(i + n)?;
        let b1 = usize_to_u32(j + n)?;
        let side_topo = TopoId::derive("op.l_bracket", "side", &format!("seg_{i}"))?;
        triangles.push([a0, a1, b1]);
        face_topos.push(side_topo);
        triangles.push([a0, b1, b0]);
        face_topos.push(side_topo);
    }

    SolidTriSurface::build(positions, triangles, face_topos)
}
