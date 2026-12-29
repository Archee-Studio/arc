use std::f64::consts::PI;

use arc_kernel::geom::Vec3;

use crate::mcad::error::StepError;
use crate::mcad::num::normalize_f64;

const LEN_EPS: f64 = 1e-12;
const ANGLE_EPS: f64 = 1e-9;
const RADIUS_TOL_MM: f64 = 1e-9;
const MIN_ARC_SEGMENTS: usize = 4;
const MAX_ARC_SEGMENTS: usize = 32;

#[derive(Debug, Clone, PartialEq)]
pub struct HarnessSpec {
    pub id: String,
    pub outer_d_mm: f64,
    pub min_bend_factor: f64,
    pub mass_kg_per_m: f64,
    pub waypoints_m: Vec<[f64; 3]>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HarnessReport {
    pub id: String,
    pub total_length_m: f64,
    pub total_mass_kg: f64,
    pub min_bend_radius_mm: f64,
    pub required_bend_radius_mm: f64,
    pub violating_corners: Vec<usize>,
    pub centerline_pts_m: Vec<[f64; 3]>,
    pub pass: bool,
}

fn to_vec3(p: [f64; 3], context: &'static str) -> Result<Vec3, StepError> {
    Ok(Vec3::new(
        normalize_f64(p[0], context)?,
        normalize_f64(p[1], context)?,
        normalize_f64(p[2], context)?,
    ))
}

fn from_vec3(v: Vec3) -> [f64; 3] {
    [v.x, v.y, v.z]
}

fn push_unique(out: &mut Vec<[f64; 3]>, pt: Vec3) {
    let arr = from_vec3(pt);
    if let Some(prev) = out.last() {
        let dx = arr[0] - prev[0];
        let dy = arr[1] - prev[1];
        let dz = arr[2] - prev[2];
        if dx * dx + dy * dy + dz * dz <= LEN_EPS * LEN_EPS {
            return;
        }
    }
    out.push(arr);
}

fn arc_segments_for_angle(phi: f64) -> usize {
    let step = PI / 24.0;
    let raw = (phi / step).ceil();
    let mut segs = MIN_ARC_SEGMENTS;
    let mut limit = MIN_ARC_SEGMENTS;
    while limit < MAX_ARC_SEGMENTS {
        if let Ok(lf) = u32::try_from(limit)
            && f64::from(lf) >= raw
        {
            segs = limit;
            break;
        }
        limit += 1;
        segs = limit;
    }
    segs
}

fn usize_to_f64(value: usize, context: &'static str) -> Result<f64, StepError> {
    let v = u32::try_from(value).map_err(|_err| StepError::IntegerOverflow { context })?;
    Ok(f64::from(v))
}

pub fn route_harness(spec: &HarnessSpec) -> Result<HarnessReport, StepError> {
    if spec.id.trim().is_empty() || spec.id != spec.id.trim() {
        return Err(StepError::InvalidParameter { name: "id", value: 0.0 });
    }
    let outer_d_mm = normalize_f64(spec.outer_d_mm, "harness.outer_d_mm")?;
    if outer_d_mm <= 0.0 {
        return Err(StepError::InvalidParameter { name: "outer_d_mm", value: outer_d_mm });
    }
    let min_bend_factor = normalize_f64(spec.min_bend_factor, "harness.min_bend_factor")?;
    if min_bend_factor <= 0.0 {
        return Err(StepError::InvalidParameter {
            name: "min_bend_factor",
            value: min_bend_factor,
        });
    }
    let mass_kg_per_m = normalize_f64(spec.mass_kg_per_m, "harness.mass_kg_per_m")?;
    if mass_kg_per_m < 0.0 {
        return Err(StepError::InvalidParameter { name: "mass_kg_per_m", value: mass_kg_per_m });
    }
    if spec.waypoints_m.len() < 2 {
        return Err(StepError::InvalidParameter {
            name: "waypoints_m.len",
            value: usize_to_f64(spec.waypoints_m.len(), "waypoints_m.len")?,
        });
    }

    let mut pts = Vec::with_capacity(spec.waypoints_m.len());
    for &wp in &spec.waypoints_m {
        pts.push(to_vec3(wp, "harness.waypoint")?);
    }

    let seg_count = pts.len() - 1;
    let mut seg_lens = Vec::with_capacity(seg_count);
    let mut seg_dirs = Vec::with_capacity(seg_count);
    let mut total_straight = 0.0_f64;

    for idx in 0..seg_count {
        let (Some(&a), Some(&b)) = (pts.get(idx), pts.get(idx + 1)) else {
            return Err(StepError::IntegerOverflow { context: "harness segment" });
        };
        let delta = b - a;
        let len = delta.norm();
        if len <= LEN_EPS {
            return Err(StepError::InvalidParameter { name: "segment_length_m", value: len });
        }
        seg_lens.push(len);
        seg_dirs.push(delta.scale(1.0 / len));
        total_straight += len;
    }

    let required_bend_radius_mm = min_bend_factor * outer_d_mm;
    let required_bend_radius_m = required_bend_radius_mm * 0.001;

    if pts.len() == 2 {
        let (Some(&p0), Some(&p1)) = (pts.first(), pts.get(1)) else {
            return Err(StepError::EmptyGeometry);
        };
        let centerline_pts_m = vec![from_vec3(p0), from_vec3(p1)];
        return Ok(HarnessReport {
            id: spec.id.clone(),
            total_length_m: total_straight,
            total_mass_kg: total_straight * mass_kg_per_m,
            min_bend_radius_mm: f64::INFINITY,
            required_bend_radius_mm,
            violating_corners: Vec::new(),
            centerline_pts_m,
            pass: true,
        });
    }

    let mut centerline = Vec::new();
    let Some(&first_pt) = pts.first() else {
        return Err(StepError::EmptyGeometry);
    };
    push_unique(&mut centerline, first_pt);

    let mut total_length_m = total_straight;
    let mut min_bend_radius_mm = f64::INFINITY;
    let mut violating_corners = Vec::new();

    for i in 1..seg_count {
        let (Some(&p_curr), Some(&d_in), Some(&d_out), Some(&len_in), Some(&len_out)) = (
            pts.get(i),
            seg_dirs.get(i - 1),
            seg_dirs.get(i),
            seg_lens.get(i - 1),
            seg_lens.get(i),
        ) else {
            return Err(StepError::IntegerOverflow { context: "harness corner" });
        };

        let dot = d_in.dot(d_out).clamp(-1.0, 1.0);
        let phi = dot.acos();
        if phi <= ANGLE_EPS {
            push_unique(&mut centerline, p_curr);
            continue;
        }
        if phi >= PI - ANGLE_EPS {
            return Err(StepError::InvalidParameter { name: "corner_deflection_rad", value: phi });
        }

        let half_phi = 0.5 * phi;
        let tan_half = half_phi.tan();
        let avail_in = if i == 1 { len_in } else { 0.5 * len_in };
        let avail_out = if i + 1 == seg_count { len_out } else { 0.5 * len_out };
        let t_max = avail_in.min(avail_out);
        let t_req = required_bend_radius_m * tan_half;
        let (t, radius_m) = if t_req <= t_max {
            (t_req, required_bend_radius_m)
        } else {
            (t_max, t_max / tan_half)
        };

        let radius_mm = radius_m * 1000.0;
        if radius_mm < min_bend_radius_mm {
            min_bend_radius_mm = radius_mm;
        }
        if radius_mm + RADIUS_TOL_MM < required_bend_radius_mm {
            violating_corners.push(i);
        }

        let arc_len = radius_m * phi;
        total_length_m -= 2.0 * t - arc_len;

        let p_start = p_curr - d_in.scale(t);
        push_unique(&mut centerline, p_start);

        let bisector_raw = d_out - d_in;
        let bis_norm = bisector_raw.norm();
        if bis_norm <= LEN_EPS {
            return Err(StepError::InvalidParameter { name: "bisector_norm", value: bis_norm });
        }
        let u_bis = bisector_raw.scale(1.0 / bis_norm);
        let center = p_curr + u_bis.scale(radius_m / half_phi.cos());
        let r0 = (p_start - center).scale(1.0 / radius_m);
        let segs = arc_segments_for_angle(phi);
        let denom = usize_to_f64(segs, "arc_segments")?;
        for s in 1..=segs {
            let frac = usize_to_f64(s, "arc_step")? / denom;
            let ang = phi * frac;
            let (sa, ca) = ang.sin_cos();
            let arc_pt = center + (r0.scale(ca) + d_in.scale(sa)).scale(radius_m);
            push_unique(&mut centerline, arc_pt);
        }
    }

    if let Some(&last_pt) = pts.last() {
        push_unique(&mut centerline, last_pt);
    }

    let pass = violating_corners.is_empty();
    Ok(HarnessReport {
        id: spec.id.clone(),
        total_length_m,
        total_mass_kg: total_length_m * mass_kg_per_m,
        min_bend_radius_mm,
        required_bend_radius_mm,
        violating_corners,
        centerline_pts_m: centerline,
        pass,
    })
}
