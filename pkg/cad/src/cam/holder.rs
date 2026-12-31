use arc_kernel::geom::Vec3;
use arc_kernel::mesh::{Lbvh, TriMesh};

use crate::cam::error::CamError;
use crate::cam::toolpath::{Move, Toolpath};

const DEFAULT_MARGIN_MM: f64 = 0.5;
const SHRINK_FIT_HALF_ANGLE_DEG: f64 = 4.5;
const SHRINK_FIT_BODY_R_MM: f64 = 21.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HolderProfile {
    Er16,
    Er20,
    Er32,
    ShrinkFit { body_radius_mm: f64, half_angle_deg: f64 },
}

impl HolderProfile {
    #[must_use]
    pub const fn default_shrink_fit() -> Self {
        Self::ShrinkFit {
            body_radius_mm: SHRINK_FIT_BODY_R_MM,
            half_angle_deg: SHRINK_FIT_HALF_ANGLE_DEG,
        }
    }

    #[must_use]
    pub fn radius_at(self, z_above_holder_mm: f64, tool_radius_mm: f64) -> f64 {
        let z = z_above_holder_mm.max(0.0);
        match self {
            Self::Er16 => 14.0,
            Self::Er20 => 17.0,
            Self::Er32 => 25.0,
            Self::ShrinkFit { body_radius_mm, half_angle_deg } => {
                let neck = (0.95 * tool_radius_mm).max(1.0);
                let cone = neck + z * half_angle_deg.to_radians().tan();
                cone.min(body_radius_mm.max(neck))
            }
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Er16 => "ER16",
            Self::Er20 => "ER20",
            Self::Er32 => "ER32",
            Self::ShrinkFit { .. } => "SHRINK_FIT_4.5DEG",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HolderCollision {
    pub operation_index: usize,
    pub move_index: usize,
    pub z_mm: f64,
    pub holder_radius_mm: f64,
    pub clearance_mm: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HolderCheckOutcome {
    pub profile: HolderProfile,
    pub stickout_mm: f64,
    pub min_clearance_mm: f64,
    pub samples_checked: usize,
}

struct HolderProbe {
    hit: Option<(f64, f64, f64)>,
    min_clr: f64,
    samples: usize,
}

fn check_holder_at(
    tip: Vec3,
    tool_radius_mm: f64,
    stickout_mm: f64,
    profile: HolderProfile,
    mesh: &TriMesh,
    bvh: &Lbvh,
    margin_mm: f64,
) -> Result<HolderProbe, CamError> {
    let bounds = mesh.aabb()?;
    let top_limit = bounds.max.z + margin_mm;
    let dz = tool_radius_mm.clamp(0.5, 4.0);
    let mut z_above = 0.0_f64;
    let max_above = (top_limit - (tip.z + stickout_mm)).max(0.0);
    let mut min_clr = f64::INFINITY;
    let mut samples = 0_usize;
    while z_above <= max_above + 1e-6 {
        let z_world = tip.z + stickout_mm + z_above;
        if z_world > top_limit {
            break;
        }
        let hr = profile.radius_at(z_above, tool_radius_mm);
        let dist = bvh.min_distance_to_point(mesh, Vec3::new(tip.x, tip.y, z_world))?.distance;
        let clr = dist - hr;
        min_clr = min_clr.min(clr);
        samples = samples.saturating_add(1);
        if dist < hr + margin_mm {
            return Ok(HolderProbe { hit: Some((z_world, hr, clr)), min_clr, samples });
        }
        z_above += dz;
    }
    Ok(HolderProbe { hit: None, min_clr, samples })
}

pub fn check_holder_clearance(
    toolpath: &Toolpath,
    tool_radius_mm: f64,
    stickout_mm: f64,
    profile: HolderProfile,
    mesh: &TriMesh,
    bvh: &Lbvh,
) -> Result<(Option<HolderCollision>, f64, usize), CamError> {
    let margin = DEFAULT_MARGIN_MM;
    let mut min_clr = f64::INFINITY;
    let mut total_samples = 0_usize;
    for (op_idx, op) in toolpath.operations.iter().enumerate() {
        let mut prev: Option<Vec3> = None;
        for (mv_idx, mv) in op.moves.iter().copied().enumerate() {
            let (start, end) = match mv {
                Move::Rapid { to }
                | Move::Linear { to, .. }
                | Move::ArcCw { to, .. }
                | Move::ArcCcw { to, .. } => (prev.unwrap_or(to), to),
                Move::Drill { xy, r_plane_z, depth_z, .. }
                | Move::Tap { xy, r_plane_z, depth_z, .. } => (
                    Vec3::new(xy[0], xy[1], r_plane_z),
                    Vec3::new(xy[0], xy[1], depth_z),
                ),
            };
            let len = start.distance(end);
            let steps = (len / 4.0).ceil().clamp(1.0, 24.0);
            let mut k = 0.0_f64;
            while k <= steps {
                let t = k / steps;
                let p = start + (end - start).scale(t);
                let probe = check_holder_at(p, tool_radius_mm, stickout_mm, profile, mesh, bvh, margin)?;
                min_clr = min_clr.min(probe.min_clr);
                total_samples = total_samples.saturating_add(probe.samples);
                if let Some((z_mm, holder_radius_mm, clearance_mm)) = probe.hit {
                    return Ok((
                        Some(HolderCollision {
                            operation_index: op_idx,
                            move_index: mv_idx,
                            z_mm,
                            holder_radius_mm,
                            clearance_mm,
                        }),
                        min_clr,
                        total_samples,
                    ));
                }
                k += 1.0;
            }
            prev = Some(end);
        }
    }
    let final_clr = if min_clr.is_finite() { min_clr } else { 100.0 };
    Ok((None, final_clr, total_samples))
}

pub fn resolve_holder_clearance(
    toolpath: &Toolpath,
    tool_radius_mm: f64,
    initial_stickout_mm: f64,
    initial_profile: HolderProfile,
    mesh: &TriMesh,
    bvh: &Lbvh,
) -> Result<HolderCheckOutcome, CamError> {
    let max_stickout = (10.0 * tool_radius_mm).max(initial_stickout_mm);
    let profiles = if matches!(initial_profile, HolderProfile::ShrinkFit { .. }) {
        vec![initial_profile]
    } else {
        vec![initial_profile, HolderProfile::default_shrink_fit()]
    };
    let mut last_collision: Option<HolderCollision> = None;
    for profile in profiles {
        let mut stickout = initial_stickout_mm.max(tool_radius_mm);
        for _ in 0..8 {
            let (col, min_clr, samples) =
                check_holder_clearance(toolpath, tool_radius_mm, stickout, profile, mesh, bvh)?;
            if col.is_none() {
                return Ok(HolderCheckOutcome {
                    profile,
                    stickout_mm: stickout,
                    min_clearance_mm: min_clr,
                    samples_checked: samples,
                });
            }
            last_collision = col;
            if stickout >= max_stickout - 1e-6 {
                break;
            }
            stickout = (stickout + 4.0).min(max_stickout);
        }
    }
    let op_name = last_collision
        .and_then(|c| toolpath.operations.get(c.operation_index))
        .map_or_else(|| toolpath.program_name.clone(), |op| op.name.clone());
    Err(CamError::ClearanceViolation {
        operation: op_name,
        safe_z: initial_stickout_mm,
        stock_top_z: max_stickout,
    })
}
