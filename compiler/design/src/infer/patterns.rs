use std::f64::consts::TAU;

use arc_solid::{Pose, V3};
use arc_syntax::nearest;
use serde::{Deserialize, Serialize};

const PLANES: [&str; 3] = ["xy", "xz", "yz"];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ThroughPlan {
    pub hosts: Vec<String>,
    pub nut: bool,
    pub flat_ring: bool,
    pub hole_kind: &'static str,
}

pub fn around_offsets(
    count: usize,
    radius_mm: f64,
    start_angle_rad: f64,
) -> Result<Vec<(f64, f64, f64)>, String> {
    if count == 0 || count > 720 {
        return Err("`around` count must be between 1 and 720".to_owned());
    }
    if !radius_mm.is_finite() || radius_mm < 0.0 {
        return Err("`around` radius must be finite and non-negative".to_owned());
    }
    let denom = u32::try_from(count)
        .ok()
        .ok_or_else(|| "`around` count too large".to_owned())?;
    let mut out = Vec::with_capacity(count);
    for i in 0..denom {
        let angle = start_angle_rad + TAU * f64::from(i) / f64::from(denom);
        let at = radius_mm * angle.cos();
        let across = radius_mm * angle.sin();
        out.push((at, across, angle));
    }
    Ok(out)
}

pub fn grid_offsets(
    nx: usize,
    ny: usize,
    step_x: f64,
    step_y: f64,
) -> Result<Vec<(f64, f64)>, String> {
    if nx == 0 || ny == 0 {
        return Err("`grid` counts must each be at least 1".to_owned());
    }
    if nx.saturating_mul(ny) > 720 {
        return Err("`grid` total count exceeds 720".to_owned());
    }
    if !step_x.is_finite() || !step_y.is_finite() {
        return Err("`grid` steps must be finite lengths".to_owned());
    }
    let nx_u = u32::try_from(nx)
        .ok()
        .ok_or_else(|| "`grid` x count too large".to_owned())?;
    let ny_u = u32::try_from(ny)
        .ok()
        .ok_or_else(|| "`grid` y count too large".to_owned())?;
    let ox = 0.5 * f64::from(nx_u - 1) * step_x;
    let oy = 0.5 * f64::from(ny_u - 1) * step_y;
    let mut out = Vec::with_capacity(nx * ny);
    for ix in 0..nx_u {
        for iy in 0..ny_u {
            out.push((f64::from(ix) * step_x - ox, f64::from(iy) * step_y - oy));
        }
    }
    Ok(out)
}

pub fn mirror_pose(pose: Pose, plane: &str) -> Result<Pose, String> {
    let reflect = |v: V3| match plane {
        "xy" => Ok(V3::new(v.x, v.y, -v.z)),
        "xz" => Ok(V3::new(v.x, -v.y, v.z)),
        "yz" => Ok(V3::new(-v.x, v.y, v.z)),
        _ => {
            let hint = nearest(plane, PLANES)
                .map_or_else(String::new, |near| format!(" (did you mean `{near}`?)"));
            Err(format!(
                "unknown mirror plane \"{plane}\"{hint}; use \"xy\", \"xz\", or \"yz\""
            ))
        }
    };
    let at = reflect(pose.at)?;
    let x = reflect(pose.x)?;
    let y = reflect(pose.y)?;
    Ok(Pose::new(at, x, y))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ThroughHardware {
    pub nut: bool,
    pub flat_ring: bool,
}

#[must_use]
pub fn through_plan(hosts: &[String], hardware: ThroughHardware) -> ThroughPlan {
    let hole_kind = if hardware.nut { "clearance" } else { "tapped" };
    ThroughPlan {
        hosts: hosts.to_vec(),
        nut: hardware.nut,
        flat_ring: hardware.flat_ring,
        hole_kind,
    }
}
