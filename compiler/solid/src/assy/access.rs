use serde::{Deserialize, Serialize};

use super::{EPS, Obstacle, box_finite, box_ordered, push_unique, vec_finite};
use crate::route::segment_aabb_dist;
use crate::vector::V3;

pub const DEFAULT_WRENCH_RADIAL_FACTOR: f64 = 1.5;

const fn default_radial_factor() -> f64 {
    DEFAULT_WRENCH_RADIAL_FACTOR
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FastenerAccess {
    pub name: String,
    pub head_pos: V3,
    pub axis: V3,
    pub fastener_d_mm: f64,
    pub fastener_len_mm: f64,
    #[serde(default = "default_radial_factor")]
    pub radial_factor: f64,
    #[serde(default)]
    pub min_withdrawal_mm: Option<f64>,
}

impl FastenerAccess {
    #[must_use]
    pub fn new(
        name: impl Into<String>,
        head_pos: V3,
        axis: V3,
        fastener_d_mm: f64,
        fastener_len_mm: f64,
    ) -> Self {
        Self {
            name: name.into(),
            head_pos,
            axis,
            fastener_d_mm,
            fastener_len_mm,
            radial_factor: DEFAULT_WRENCH_RADIAL_FACTOR,
            min_withdrawal_mm: None,
        }
    }

    #[must_use]
    pub const fn with_radial_factor(mut self, radial_factor: f64) -> Self {
        self.radial_factor = radial_factor;
        self
    }

    #[must_use]
    pub const fn with_min_withdrawal(mut self, min_withdrawal_mm: f64) -> Self {
        self.min_withdrawal_mm = Some(min_withdrawal_mm);
        self
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BearingAccess {
    pub name: String,
    pub inner_ring_radial_thick_mm: f64,
    #[serde(default)]
    pub outer_ring_radial_thick_mm: Option<f64>,
    pub inner_shoulder_height_mm: f64,
    #[serde(default)]
    pub outer_shoulder_height_mm: Option<f64>,
    #[serde(default)]
    pub has_puller_slot: bool,
    #[serde(default)]
    pub seat_center: Option<V3>,
    #[serde(default)]
    pub pull_axis: Option<V3>,
    #[serde(default)]
    pub jaw_radius_mm: f64,
    #[serde(default)]
    pub jaw_depth_mm: f64,
}

impl BearingAccess {
    #[must_use]
    pub fn new(
        name: impl Into<String>,
        inner_ring_radial_thick_mm: f64,
        inner_shoulder_height_mm: f64,
    ) -> Self {
        Self {
            name: name.into(),
            inner_ring_radial_thick_mm,
            outer_ring_radial_thick_mm: None,
            inner_shoulder_height_mm,
            outer_shoulder_height_mm: None,
            has_puller_slot: false,
            seat_center: None,
            pull_axis: None,
            jaw_radius_mm: 0.0,
            jaw_depth_mm: 0.0,
        }
    }

    #[must_use]
    pub const fn with_outer_ring(
        mut self,
        outer_ring_radial_thick_mm: f64,
        outer_shoulder_height_mm: f64,
    ) -> Self {
        self.outer_ring_radial_thick_mm = Some(outer_ring_radial_thick_mm);
        self.outer_shoulder_height_mm = Some(outer_shoulder_height_mm);
        self
    }

    #[must_use]
    pub const fn with_puller_slot(mut self) -> Self {
        self.has_puller_slot = true;
        self
    }

    #[must_use]
    pub const fn with_jaw_corridor(
        mut self,
        seat_center: V3,
        pull_axis: V3,
        jaw_radius_mm: f64,
        jaw_depth_mm: f64,
    ) -> Self {
        self.seat_center = Some(seat_center);
        self.pull_axis = Some(pull_axis);
        self.jaw_radius_mm = jaw_radius_mm;
        self.jaw_depth_mm = jaw_depth_mm;
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccessIssue {
    NonFiniteInput,
    InvalidFastener,
    InvalidBearing,
    InvalidObstacle,
    WrenchRadialBlocked,
    WrenchWithdrawalBlocked,
    BearingInnerGripBlocked,
    BearingOuterGripBlocked,
    BearingJawBlocked,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AccessFinding {
    pub target: String,
    pub issue: AccessIssue,
    pub obstacle: Option<String>,
    pub required_mm: f64,
    pub actual_mm: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AccessReport {
    pub passed: bool,
    pub fasteners_checked: usize,
    pub bearings_checked: usize,
    pub findings: Vec<AccessFinding>,
    pub issues: Vec<AccessIssue>,
}

fn check_fastener(
    f: &FastenerAccess,
    obstacles: &[&Obstacle],
    issues: &mut Vec<AccessIssue>,
    findings: &mut Vec<AccessFinding>,
) {
    let withdrawal_extra_ok = f
        .min_withdrawal_mm
        .is_none_or(|w| w.is_finite() && w >= 0.0);
    if !vec_finite(f.head_pos)
        || !vec_finite(f.axis)
        || !f.fastener_d_mm.is_finite()
        || !f.fastener_len_mm.is_finite()
        || !f.radial_factor.is_finite()
        || f.min_withdrawal_mm.is_some_and(|w| !w.is_finite())
    {
        push_unique(issues, AccessIssue::NonFiniteInput);
        return;
    }
    let axis_len = f.axis.size();
    if axis_len <= EPS
        || f.fastener_d_mm <= 0.0
        || f.fastener_len_mm <= 0.0
        || f.radial_factor <= 0.0
        || !withdrawal_extra_ok
    {
        push_unique(issues, AccessIssue::InvalidFastener);
        return;
    }

    let unit_axis = f.axis * (1.0 / axis_len);
    let required_r = f.radial_factor * f.fastener_d_mm;
    let withdrawal_h = f
        .min_withdrawal_mm
        .unwrap_or(f.fastener_len_mm)
        .max(f.fastener_len_mm);
    let end = f.head_pos + unit_axis * withdrawal_h;

    for obs in obstacles {
        let radial_dist = segment_aabb_dist(f.head_pos, f.head_pos, &obs.bounds);
        if radial_dist < required_r - EPS {
            push_unique(issues, AccessIssue::WrenchRadialBlocked);
            findings.push(AccessFinding {
                target: f.name.clone(),
                issue: AccessIssue::WrenchRadialBlocked,
                obstacle: Some(obs.name.clone()),
                required_mm: required_r,
                actual_mm: radial_dist,
            });
            continue;
        }
        let corridor_dist = segment_aabb_dist(f.head_pos, end, &obs.bounds);
        if corridor_dist < required_r - EPS {
            push_unique(issues, AccessIssue::WrenchWithdrawalBlocked);
            findings.push(AccessFinding {
                target: f.name.clone(),
                issue: AccessIssue::WrenchWithdrawalBlocked,
                obstacle: Some(obs.name.clone()),
                required_mm: required_r,
                actual_mm: corridor_dist,
            });
        }
    }
}

fn check_support(
    b: &BearingAccess,
    obstacles: &[&Obstacle],
    issues: &mut Vec<AccessIssue>,
    findings: &mut Vec<AccessFinding>,
) {
    if !b.inner_ring_radial_thick_mm.is_finite()
        || !b.inner_shoulder_height_mm.is_finite()
        || b.outer_ring_radial_thick_mm.is_some_and(|v| !v.is_finite())
        || b.outer_shoulder_height_mm.is_some_and(|v| !v.is_finite())
        || !b.jaw_radius_mm.is_finite()
        || !b.jaw_depth_mm.is_finite()
        || b.seat_center.is_some_and(|v| !vec_finite(v))
        || b.pull_axis.is_some_and(|v| !vec_finite(v))
    {
        push_unique(issues, AccessIssue::NonFiniteInput);
        return;
    }
    let outer_pair_ok = match (b.outer_ring_radial_thick_mm, b.outer_shoulder_height_mm) {
        (Some(t), Some(h)) => t > 0.0 && h >= 0.0,
        (None, None) => true,
        _ => false,
    };
    if b.inner_ring_radial_thick_mm <= 0.0
        || b.inner_shoulder_height_mm < 0.0
        || b.jaw_radius_mm < 0.0
        || b.jaw_depth_mm < 0.0
        || !outer_pair_ok
    {
        push_unique(issues, AccessIssue::InvalidBearing);
        return;
    }

    if !b.has_puller_slot {
        if b.inner_shoulder_height_mm >= b.inner_ring_radial_thick_mm - EPS {
            push_unique(issues, AccessIssue::BearingInnerGripBlocked);
            findings.push(AccessFinding {
                target: b.name.clone(),
                issue: AccessIssue::BearingInnerGripBlocked,
                obstacle: None,
                required_mm: b.inner_ring_radial_thick_mm,
                actual_mm: b.inner_shoulder_height_mm,
            });
        }
        if let (Some(outer_thick), Some(outer_sh)) =
            (b.outer_ring_radial_thick_mm, b.outer_shoulder_height_mm)
            && outer_sh >= outer_thick - EPS
        {
            push_unique(issues, AccessIssue::BearingOuterGripBlocked);
            findings.push(AccessFinding {
                target: b.name.clone(),
                issue: AccessIssue::BearingOuterGripBlocked,
                obstacle: None,
                required_mm: outer_thick,
                actual_mm: outer_sh,
            });
        }
    }

    if let (Some(center), Some(axis)) = (b.seat_center, b.pull_axis)
        && b.jaw_radius_mm > 0.0
        && b.jaw_depth_mm > 0.0
    {
        let len = axis.size();
        if len <= EPS {
            push_unique(issues, AccessIssue::InvalidBearing);
            return;
        }
        let unit = axis * (1.0 / len);
        let behind = center - unit * b.jaw_depth_mm;
        for obs in obstacles {
            let dist = segment_aabb_dist(center, behind, &obs.bounds);
            if dist < b.jaw_radius_mm - EPS {
                push_unique(issues, AccessIssue::BearingJawBlocked);
                findings.push(AccessFinding {
                    target: b.name.clone(),
                    issue: AccessIssue::BearingJawBlocked,
                    obstacle: Some(obs.name.clone()),
                    required_mm: b.jaw_radius_mm,
                    actual_mm: dist,
                });
            }
        }
    }
}

#[must_use]
pub fn prove_tool_access(
    fasteners: &[FastenerAccess],
    bearings: &[BearingAccess],
    obstacles: &[Obstacle],
) -> AccessReport {
    let mut issues = Vec::new();
    let mut findings = Vec::new();
    let mut valid_obstacles = Vec::with_capacity(obstacles.len());
    for obs in obstacles {
        if !box_finite(obs.bounds) {
            push_unique(&mut issues, AccessIssue::NonFiniteInput);
            continue;
        }
        if !box_ordered(obs.bounds) {
            push_unique(&mut issues, AccessIssue::InvalidObstacle);
            continue;
        }
        valid_obstacles.push(obs);
    }

    for f in fasteners {
        check_fastener(f, &valid_obstacles, &mut issues, &mut findings);
    }
    for b in bearings {
        check_support(b, &valid_obstacles, &mut issues, &mut findings);
    }

    let passed = issues.is_empty();
    AccessReport {
        passed,
        fasteners_checked: fasteners.len(),
        bearings_checked: bearings.len(),
        findings,
        issues,
    }
}
