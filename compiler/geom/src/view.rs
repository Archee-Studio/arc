use crate::GeomError;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrthoViewKind {
    Plan,
    Front,
    Side,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrthoAngle {
    FirstAngleTcvn,
    ThirdAngleIso,
}

pub fn decode_angle(mode: u32) -> Result<OrthoAngle, GeomError> {
    match mode {
        0 => Ok(OrthoAngle::FirstAngleTcvn),
        1 => Ok(OrthoAngle::ThirdAngleIso),
        _ => Err(GeomError::Unsupported("unknown projection angle")),
    }
}

pub fn decode_view(mode: u32) -> Result<OrthoViewKind, GeomError> {
    match mode {
        0 => Ok(OrthoViewKind::Plan),
        1 => Ok(OrthoViewKind::Front),
        2 => Ok(OrthoViewKind::Side),
        _ => Err(GeomError::Unsupported("unknown view kind")),
    }
}

#[must_use]
pub fn project_ortho(
    angle: OrthoAngle,
    side_k_mm: f64,
    view: OrthoViewKind,
    p: [f64; 3],
) -> [f64; 2] {
    match view {
        OrthoViewKind::Plan => [p[0], p[1]],
        OrthoViewKind::Front => [p[0], p[2]],
        OrthoViewKind::Side => match angle {
            OrthoAngle::FirstAngleTcvn => [side_k_mm - p[1], p[2]],
            OrthoAngle::ThirdAngleIso => [side_k_mm + p[1], p[2]],
        },
    }
}

#[must_use]
pub fn unproject_drag(angle: OrthoAngle, view: OrthoViewKind, delta_2d: [f64; 2]) -> [f64; 3] {
    match view {
        OrthoViewKind::Plan => [delta_2d[0], delta_2d[1], 0.0],
        OrthoViewKind::Front => [delta_2d[0], 0.0, delta_2d[1]],
        OrthoViewKind::Side => match angle {
            OrthoAngle::FirstAngleTcvn => [0.0, -delta_2d[0], delta_2d[1]],
            OrthoAngle::ThirdAngleIso => [0.0, delta_2d[0], delta_2d[1]],
        },
    }
}

#[must_use]
pub fn sync_three_view_drag(
    angle: OrthoAngle,
    side_k_mm: f64,
    view: OrthoViewKind,
    center: [f64; 3],
    delta_2d: [f64; 2],
) -> [f64; 9] {
    let d3 = unproject_drag(angle, view, delta_2d);
    let next = [center[0] + d3[0], center[1] + d3[1], center[2] + d3[2]];
    let front = project_ortho(angle, side_k_mm, OrthoViewKind::Front, next);
    let plan = project_ortho(angle, side_k_mm, OrthoViewKind::Plan, next);
    let side = project_ortho(angle, side_k_mm, OrthoViewKind::Side, next);
    [
        next[0], next[1], next[2], front[0], front[1], plan[0], plan[1], side[0], side[1],
    ]
}

#[cfg(test)]
#[path = "view.test.rs"]
mod tests;
