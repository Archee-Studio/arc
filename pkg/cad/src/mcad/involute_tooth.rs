use std::f64::consts::{PI, TAU};

use arc_kernel::geom::{TopoId, Vec3};
use arc_kernel::mesh::TriMesh;

use crate::mcad::error::StepError;
use crate::mcad::num::normalize_f64;

const MIN_TEETH: u32 = 4;
const MIN_FLANK_SAMPLES: usize = 2;
const TIP_ARC_SEGMENTS: usize = 3;
const FILLET_ARC_SEGMENTS: usize = 4;
const ROOT_ARC_SEGMENTS: usize = 4;
const EPS: f64 = 1e-12;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InvoluteGearSpec {
    pub module_mm: f64,
    pub teeth: u32,
    pub pressure_angle_deg: f64,
    pub helix_angle_deg: f64,
    pub profile_shift_x: f64,
    pub face_width_mm: f64,
    pub bore_d_mm: f64,
    pub flank_samples: usize,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct GearGeom {
    pub(super) z: u32,
    pub(super) pitch_ang: f64,
    pub(super) r_pitch: f64,
    pub(super) r_base: f64,
    pub(super) r_tip: f64,
    pub(super) r_root: f64,
    pub(super) r_bore: f64,
    pub(super) half_tooth_ang: f64,
    pub(super) inv_alpha_t: f64,
    pub(super) t_start: f64,
    pub(super) t_tip: f64,
    pub(super) half_tip_ang: f64,
    pub(super) helix_rad: f64,
}

fn require_positive(value: f64, name: &'static str) -> Result<f64, StepError> {
    let v = normalize_f64(value, name)?;
    if v <= 0.0 {
        return Err(StepError::InvalidParameter { name, value: v });
    }
    Ok(v)
}

pub(super) fn usize_to_f64(value: usize, context: &'static str) -> Result<f64, StepError> {
    let v = u32::try_from(value).map_err(|_err| StepError::IntegerOverflow { context })?;
    Ok(f64::from(v))
}

pub(super) fn compute_geom(spec: &InvoluteGearSpec) -> Result<GearGeom, StepError> {
    if spec.teeth < MIN_TEETH {
        return Err(StepError::InvalidParameter {
            name: "teeth",
            value: f64::from(spec.teeth),
        });
    }
    if spec.flank_samples < MIN_FLANK_SAMPLES {
        return Err(StepError::InvalidParameter {
            name: "flank_samples",
            value: usize_to_f64(spec.flank_samples, "flank_samples")?,
        });
    }
    let module_n = require_positive(spec.module_mm, "module_mm")?;
    let face_width = require_positive(spec.face_width_mm, "face_width_mm")?;
    let _ = face_width;
    let bore_d = require_positive(spec.bore_d_mm, "bore_d_mm")?;
    let alpha_n_deg = normalize_f64(spec.pressure_angle_deg, "pressure_angle_deg")?;
    if alpha_n_deg <= 0.0 || alpha_n_deg >= 45.0 {
        return Err(StepError::InvalidParameter {
            name: "pressure_angle_deg",
            value: alpha_n_deg,
        });
    }
    let beta_deg = normalize_f64(spec.helix_angle_deg, "helix_angle_deg")?;
    if beta_deg.abs() >= 60.0 {
        return Err(StepError::InvalidParameter {
            name: "helix_angle_deg",
            value: beta_deg,
        });
    }
    let x = normalize_f64(spec.profile_shift_x, "profile_shift_x")?;

    let alpha_n = alpha_n_deg.to_radians();
    let beta = beta_deg.to_radians();
    let cos_beta = beta.cos();
    let m_t = module_n / cos_beta;
    let alpha_t = (alpha_n.tan() / cos_beta).atan();
    let z_f = f64::from(spec.teeth);
    let r_pitch = 0.5 * m_t * z_f;
    let r_base = r_pitch * alpha_t.cos();
    let r_tip = r_pitch + (1.0 + x) * module_n;
    let r_root = r_pitch - (1.25 - x) * module_n;
    let r_bore = 0.5 * bore_d;

    if r_root <= EPS {
        return Err(StepError::InvalidParameter { name: "r_root", value: r_root });
    }
    if r_bore >= r_root {
        return Err(StepError::InvalidParameter { name: "bore_d_mm", value: bore_d });
    }
    if r_tip <= r_base {
        return Err(StepError::InvalidParameter { name: "r_tip", value: r_tip });
    }

    let inv_alpha_t = alpha_t.tan() - alpha_t;
    let pitch_ang = TAU / z_f;
    let half_tooth_ang = (0.5 * PI + 2.0 * x * alpha_n.tan()) / z_f;
    if half_tooth_ang <= EPS || half_tooth_ang >= 0.5 * pitch_ang {
        return Err(StepError::InvalidParameter {
            name: "profile_shift_x",
            value: x,
        });
    }

    let r_start = r_base.max(r_root);
    let t_start = if r_start > r_base {
        ((r_start / r_base).powi(2) - 1.0).max(0.0).sqrt()
    } else {
        0.0
    };
    let t_tip = ((r_tip / r_base).powi(2) - 1.0).max(0.0).sqrt();
    let inv_tip = t_tip - t_tip.atan();
    let half_tip_ang = half_tooth_ang + inv_alpha_t - inv_tip;
    if half_tip_ang <= EPS {
        return Err(StepError::InvalidParameter {
            name: "profile_shift_x",
            value: x,
        });
    }

    let inv_start = t_start - t_start.atan();
    let theta_start = half_tooth_ang + inv_alpha_t - inv_start;
    if theta_start >= 0.5 * pitch_ang - EPS {
        return Err(StepError::InvalidParameter {
            name: "teeth",
            value: z_f,
        });
    }

    Ok(GearGeom {
        z: spec.teeth,
        pitch_ang,
        r_pitch,
        r_base,
        r_tip,
        r_root,
        r_bore,
        half_tooth_ang,
        inv_alpha_t,
        t_start,
        t_tip,
        half_tip_ang,
        helix_rad: beta,
    })
}

pub(super) fn rotate2(p: [f64; 2], angle: f64) -> [f64; 2] {
    let (s, c) = angle.sin_cos();
    [p[0] * c - p[1] * s, p[0] * s + p[1] * c]
}

pub(super) fn involute_pt(r_base: f64, t: f64) -> [f64; 2] {
    let (s, c) = t.sin_cos();
    [r_base * (c + t * s), r_base * (s - t * c)]
}

fn push_polar(out: &mut Vec<[f64; 2]>, r: f64, ang: f64) {
    let (s, c) = ang.sin_cos();
    out.push([r * c, r * s]);
}

fn build_single_tooth_loop(geom: &GearGeom, flank_samples: usize) -> Result<Vec<[f64; 2]>, StepError> {
    let mut pts = Vec::with_capacity(
        flank_samples * 2 + TIP_ARC_SEGMENTS + FILLET_ARC_SEGMENTS * 2 + ROOT_ARC_SEGMENTS + 4,
    );
    let phi_base = -(geom.half_tooth_ang + geom.inv_alpha_t);
    let inv_start = geom.t_start - geom.t_start.atan();
    let theta_base = geom.half_tooth_ang + geom.inv_alpha_t - inv_start;
    let space_half = 0.5 * geom.pitch_ang - theta_base;

    let (rho, r_tan, theta_c) = if geom.r_root + EPS < geom.r_base {
        let sin_s = space_half.sin();
        let rho_space = if sin_s < 1.0 - EPS {
            geom.r_root * sin_s / (1.0 - sin_s)
        } else {
            0.0
        };
        let rho_rad = (geom.r_base * geom.r_base - geom.r_root * geom.r_root) / (2.0 * geom.r_root);
        let rho = rho_rad.min(0.95 * rho_space);
        if rho > EPS {
            let r_c = geom.r_root + rho;
            let delta = (rho / r_c).clamp(-1.0, 1.0).asin();
            (rho, r_c * delta.cos(), theta_base + delta)
        } else {
            (0.0, geom.r_base, theta_base)
        }
    } else {
        (0.0, geom.r_root, theta_base)
    };

    let denom = usize_to_f64(flank_samples, "flank_samples")?;
    for i in 0..=flank_samples {
        let frac = usize_to_f64(i, "flank_idx")? / denom;
        let t = geom.t_start + (geom.t_tip - geom.t_start) * frac;
        pts.push(rotate2(involute_pt(geom.r_base, t), phi_base));
    }

    for i in 1..TIP_ARC_SEGMENTS {
        let frac = usize_to_f64(i, "tip_idx")? / usize_to_f64(TIP_ARC_SEGMENTS, "tip_segs")?;
        let ang = -geom.half_tip_ang + 2.0 * geom.half_tip_ang * frac;
        push_polar(&mut pts, geom.r_tip, ang);
    }

    for i in (0..=flank_samples).rev() {
        let frac = usize_to_f64(i, "flank_idx")? / denom;
        let t = geom.t_start + (geom.t_tip - geom.t_start) * frac;
        let p = rotate2(involute_pt(geom.r_base, t), phi_base);
        pts.push([p[0], -p[1]]);
    }

    if rho > EPS {
        let r_c = geom.r_root + rho;
        let center = [r_c * theta_c.cos(), r_c * theta_c.sin()];
        let a_start = (r_tan * theta_base.sin() - center[1]).atan2(r_tan * theta_base.cos() - center[0]);
        let a_end = (geom.r_root * theta_c.sin() - center[1]).atan2(geom.r_root * theta_c.cos() - center[0]);
        let mut da = a_end - a_start;
        while da <= -PI {
            da += TAU;
        }
        while da > PI {
            da -= TAU;
        }
        for i in 1..=FILLET_ARC_SEGMENTS {
            let frac = usize_to_f64(i, "fillet_idx")?
                / usize_to_f64(FILLET_ARC_SEGMENTS, "fillet_segs")?;
            let a = a_start + da * frac;
            pts.push([center[0] + rho * a.cos(), center[1] + rho * a.sin()]);
        }
    }

    let root_start = theta_c;
    let root_end = geom.pitch_ang - theta_c;
    if root_end > root_start + EPS {
        for i in 1..ROOT_ARC_SEGMENTS {
            let frac =
                usize_to_f64(i, "root_idx")? / usize_to_f64(ROOT_ARC_SEGMENTS, "root_segs")?;
            let ang = root_start + (root_end - root_start) * frac;
            push_polar(&mut pts, geom.r_root, ang);
        }
    }

    if rho > EPS {
        let r_c = geom.r_root + rho;
        let sym_c = geom.pitch_ang - theta_c;
        let sym_b = geom.pitch_ang - theta_base;
        let center = [r_c * sym_c.cos(), r_c * sym_c.sin()];
        let a_start = (geom.r_root * sym_c.sin() - center[1]).atan2(geom.r_root * sym_c.cos() - center[0]);
        let a_end = (r_tan * sym_b.sin() - center[1]).atan2(r_tan * sym_b.cos() - center[0]);
        let mut da = a_end - a_start;
        while da <= -PI {
            da += TAU;
        }
        while da > PI {
            da -= TAU;
        }
        for i in 0..FILLET_ARC_SEGMENTS {
            let frac = usize_to_f64(i, "fillet_idx")?
                / usize_to_f64(FILLET_ARC_SEGMENTS, "fillet_segs")?;
            let a = a_start + da * frac;
            pts.push([center[0] + rho * a.cos(), center[1] + rho * a.sin()]);
        }
    } else if root_end <= root_start + EPS {
        push_polar(&mut pts, geom.r_root, 0.5 * geom.pitch_ang);
    }

    Ok(pts)
}

fn dedup_close(pts: Vec<[f64; 2]>) -> Vec<[f64; 2]> {
    let mut out: Vec<[f64; 2]> = Vec::with_capacity(pts.len());
    for p in pts {
        if let Some(prev) = out.last() {
            let dx = p[0] - prev[0];
            let dy = p[1] - prev[1];
            if dx * dx + dy * dy <= EPS * EPS {
                continue;
            }
        }
        out.push(p);
    }
    if out.len() > 1
        && let (Some(first), Some(last)) = (out.first(), out.last())
    {
        let dx = first[0] - last[0];
        let dy = first[1] - last[1];
        if dx * dx + dy * dy <= EPS * EPS {
            let _ = out.pop();
        }
    }
    out
}

pub fn generate_involute_2d_outline(spec: &InvoluteGearSpec) -> Result<Vec<[f64; 2]>, StepError> {
    let geom = compute_geom(spec)?;
    outline_from_geom(&geom, spec.flank_samples)
}

fn outline_from_geom(geom: &GearGeom, flank_samples: usize) -> Result<Vec<[f64; 2]>, StepError> {
    let tooth = build_single_tooth_loop(geom, flank_samples)?;
    let capacity = tooth
        .len()
        .checked_mul(usize::try_from(geom.z).map_err(|_err| StepError::IntegerOverflow {
            context: "gear tooth count",
        })?)
        .ok_or(StepError::IntegerOverflow { context: "gear outline capacity" })?;
    let mut outline = Vec::with_capacity(capacity);
    for k in 0..geom.z {
        let ang = f64::from(k) * geom.pitch_ang;
        for &p in &tooth {
            outline.push(rotate2(p, ang));
        }
    }
    Ok(dedup_close(outline))
}

fn push_quad(
    mesh: &mut TriMesh,
    a: u32,
    b: u32,
    c: u32,
    d: u32,
    topo: TopoId,
) -> Result<(), StepError> {
    mesh.push_triangle([a, b, c], topo)?;
    mesh.push_triangle([a, c, d], topo)?;
    Ok(())
}

pub fn generate_involute_3d_mesh(
    spec: &InvoluteGearSpec,
    axial_slices: usize,
) -> Result<TriMesh, StepError> {
    if axial_slices == 0 {
        return Err(StepError::InvalidParameter { name: "axial_slices", value: 0.0 });
    }
    let geom = compute_geom(spec)?;
    let outline = outline_from_geom(&geom, spec.flank_samples)?;
    let n = outline.len();
    if n < 3 {
        return Err(StepError::EmptyGeometry);
    }
    let bore_pts: Vec<[f64; 2]> = outline
        .iter()
        .map(|p| {
            let ang = p[1].atan2(p[0]);
            [geom.r_bore * ang.cos(), geom.r_bore * ang.sin()]
        })
        .collect();

    let delta_theta = (spec.face_width_mm * geom.helix_rad.tan()) / geom.r_pitch;
    let slice_count = axial_slices
        .checked_add(1)
        .ok_or(StepError::IntegerOverflow { context: "axial slices" })?;
    let denom = usize_to_f64(axial_slices, "axial_slices")?;

    let topo_outer = TopoId::derive("mcad.involute_gear", "outer_teeth", "0")?;
    let topo_bore = TopoId::derive("mcad.involute_gear", "bore", "0")?;
    let topo_top = TopoId::derive("mcad.involute_gear", "top_cap", "0")?;
    let topo_bot = TopoId::derive("mcad.involute_gear", "bottom_cap", "0")?;

    let mut mesh = TriMesh::default();
    let mut outer_rings: Vec<Vec<u32>> = Vec::with_capacity(slice_count);
    let mut inner_rings: Vec<Vec<u32>> = Vec::with_capacity(slice_count);

    for s in 0..=axial_slices {
        let frac = usize_to_f64(s, "slice_idx")? / denom;
        let z = spec.face_width_mm * frac;
        let twist = delta_theta * frac;
        let mut o_ring = Vec::with_capacity(n);
        let mut i_ring = Vec::with_capacity(n);
        for (&po, &pi) in outline.iter().zip(bore_pts.iter()) {
            let ro = rotate2(po, twist);
            let ri = rotate2(pi, twist);
            o_ring.push(mesh.push_vertex(Vec3::new(ro[0], ro[1], z))?);
            i_ring.push(mesh.push_vertex(Vec3::new(ri[0], ri[1], z))?);
        }
        outer_rings.push(o_ring);
        inner_rings.push(i_ring);
    }

    for s in 0..axial_slices {
        let (Some(o0), Some(o1), Some(i0), Some(i1)) = (
            outer_rings.get(s),
            outer_rings.get(s + 1),
            inner_rings.get(s),
            inner_rings.get(s + 1),
        ) else {
            return Err(StepError::IntegerOverflow { context: "ring index" });
        };
        for idx in 0..n {
            let next = (idx + 1) % n;
            let (Some(&o0a), Some(&o0b), Some(&o1a), Some(&o1b)) =
                (o0.get(idx), o0.get(next), o1.get(idx), o1.get(next))
            else {
                return Err(StepError::IntegerOverflow { context: "outer ring vertex" });
            };
            push_quad(&mut mesh, o0a, o0b, o1b, o1a, topo_outer)?;

            let (Some(&i0a), Some(&i0b), Some(&i1a), Some(&i1b)) =
                (i0.get(idx), i0.get(next), i1.get(idx), i1.get(next))
            else {
                return Err(StepError::IntegerOverflow { context: "inner ring vertex" });
            };
            push_quad(&mut mesh, i0a, i1a, i1b, i0b, topo_bore)?;
        }
    }

    let (Some(o_bot), Some(i_bot), Some(o_top), Some(i_top)) = (
        outer_rings.first(),
        inner_rings.first(),
        outer_rings.last(),
        inner_rings.last(),
    ) else {
        return Err(StepError::EmptyGeometry);
    };

    for idx in 0..n {
        let next = (idx + 1) % n;
        let (Some(&ob0), Some(&ob1), Some(&ib0), Some(&ib1)) =
            (o_bot.get(idx), o_bot.get(next), i_bot.get(idx), i_bot.get(next))
        else {
            return Err(StepError::IntegerOverflow { context: "bottom cap vertex" });
        };
        push_quad(&mut mesh, ib0, ib1, ob1, ob0, topo_bot)?;

        let (Some(&ot0), Some(&ot1), Some(&it0), Some(&it1)) =
            (o_top.get(idx), o_top.get(next), i_top.get(idx), i_top.get(next))
        else {
            return Err(StepError::IntegerOverflow { context: "top cap vertex" });
        };
        push_quad(&mut mesh, it0, ot0, ot1, it1, topo_top)?;
    }

    Ok(mesh)
}


mod step_brep;
pub use step_brep::emit_involute_gear_step_ap242;
