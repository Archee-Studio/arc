use std::collections::HashSet;
use std::f64::consts::TAU;

use arc_kernel::solid::{Pose, V3};

use crate::lower::text::nearest;

const DIRECTIONS: [&str; 10] = [
    "front", "back", "left", "right", "top", "bottom", "up", "down", "out", "in",
];
const PLANES: [&str; 3] = ["xy", "xz", "yz"];

pub(crate) fn validate_direction(word: &str) -> Result<&'static str, String> {
    if let Some(found) = DIRECTIONS.into_iter().find(|known| *known == word) {
        return Ok(found);
    }
    let fix = nearest(word, DIRECTIONS).map_or_else(
        || format!("use one of {}", DIRECTIONS.join(", ")),
        |near| format!("did you mean `{near}`?"),
    );
    Err(format!("unknown direction \"{word}\"; {fix}"))
}

pub(crate) fn facing_to_flip(facing: &str) -> Result<bool, String> {
    match facing {
        "out" => Ok(false),
        "in" => Ok(true),
        _ => {
            let hint = nearest(facing, ["out", "in"])
                .map_or_else(String::new, |near| format!(" (did you mean `{near}`?)"));
            Err(format!(
                "invalid `facing` value \"{facing}\"{hint}; use \"out\" or \"in\""
            ))
        }
    }
}

pub(crate) fn along_to_view(axis: &str) -> Result<&'static str, String> {
    match axis {
        "x" => Ok("right"),
        "y" => Ok("back"),
        "z" => Ok("top"),
        _ => {
            let hint = nearest(axis, ["x", "y", "z"])
                .map_or_else(String::new, |near| format!(" (did you mean `{near}`?)"));
            Err(format!(
                "invalid `along` axis \"{axis}\"{hint}; use \"x\", \"y\", or \"z\""
            ))
        }
    }
}

#[must_use]
pub(crate) fn resolve_export_chain(exports: &[(String, String)], name: &str) -> Option<String> {
    let mut current = name.to_owned();
    let mut seen = HashSet::new();
    let mut resolved = false;
    while seen.insert(current.clone()) {
        let Some((_, target)) = exports.iter().find(|(alias, _)| alias == &current) else {
            break;
        };
        resolved = true;
        current.clone_from(target);
    }
    resolved.then_some(current)
}

pub(crate) fn around_offsets(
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

pub(crate) fn grid_offsets(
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

pub(crate) fn mirror_pose(pose: Pose, plane: &str) -> Result<Pose, String> {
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

#[must_use]
pub(crate) fn mesh_center_distance(
    module_mm: f64,
    z1: f64,
    z2: f64,
    helix_angle_rad: f64,
) -> Option<f64> {
    if !module_mm.is_finite()
        || !z1.is_finite()
        || !z2.is_finite()
        || !helix_angle_rad.is_finite()
        || module_mm <= 0.0
        || z1 <= 0.0
        || z2 <= 0.0
    {
        return None;
    }
    let cos_beta = helix_angle_rad.cos();
    if cos_beta.abs() < 1e-6 {
        return None;
    }
    let dist = module_mm * (z1 + z2) / (2.0 * cos_beta.abs());
    dist.is_finite().then_some(dist)
}
