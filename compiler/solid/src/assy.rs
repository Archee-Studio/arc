mod access;
mod kinematic;
mod stepped_seats;
mod steps;
mod witness;

use serde::{Deserialize, Serialize};

use crate::vector::{Box3, V3};

pub use access::{
    AccessFinding, AccessIssue, AccessReport, BearingAccess, DEFAULT_WRENCH_RADIAL_FACTOR,
    FastenerAccess, prove_tool_access,
};
pub use kinematic::{
    DEFAULT_KINEMATIC_SAMPLES, KinematicHit, KinematicIssue, KinematicReport,
    MAX_KINEMATIC_SAMPLES, Motion, SweptPart, prove_kinematic_sweep,
};
pub use stepped_seats::{
    DEFAULT_SCORING_TOL_MM, MountPlan, MountedPart, ShaftJournal, ShaftStepFinding, ShaftStepIssue,
    ShaftStepReport, SlideEnd, prove_journal_monotonicity,
};
pub use steps::{
    AssyPart, DisassemblyIssue, DisassemblyReport, DisassemblyStep, RemoveDir, prove_disassembly,
};

pub(crate) const EPS: f64 = 1e-9;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Obstacle {
    pub name: String,
    pub bounds: Box3,
}

impl Obstacle {
    #[must_use]
    pub fn new(name: impl Into<String>, bounds: Box3) -> Self {
        Self {
            name: name.into(),
            bounds,
        }
    }
}

pub(crate) fn push_unique<T: PartialEq>(items: &mut Vec<T>, item: T) {
    if !items.contains(&item) {
        items.push(item);
    }
}

pub(crate) fn usize_to_f64(value: usize) -> f64 {
    u32::try_from(value).map_or(f64::from(u32::MAX), f64::from)
}

pub(crate) const fn vec_finite(v: V3) -> bool {
    v.x.is_finite() && v.y.is_finite() && v.z.is_finite()
}

pub(crate) const fn box_finite(b: Box3) -> bool {
    vec_finite(b.low) && vec_finite(b.high)
}

pub(crate) fn box_ordered(b: Box3) -> bool {
    b.low.x <= b.high.x + EPS && b.low.y <= b.high.y + EPS && b.low.z <= b.high.z + EPS
}

pub(crate) fn rotate_vec_sc(v: V3, unit_axis: V3, sin: f64, cos: f64) -> V3 {
    let term1 = v * cos;
    let term2 = unit_axis.cross(v) * sin;
    let term3 = unit_axis * (unit_axis.dot(v) * (1.0 - cos));
    term1 + term2 + term3
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Obb {
    pub(crate) center: V3,
    pub(crate) half: V3,
    pub(crate) axes: [V3; 3],
}

impl Obb {
    pub(crate) fn from_box(b: Box3) -> Self {
        Self {
            center: b.middle(),
            half: (b.high - b.low) * 0.5,
            axes: [V3::X, V3::Y, V3::Z],
        }
    }

    #[cfg(test)]
    pub(crate) fn translated(b: Box3, shift: V3) -> Self {
        let base = Self::from_box(b);
        Self {
            center: base.center + shift,
            ..base
        }
    }

    #[cfg(test)]
    pub(crate) fn rotated(b: Box3, pivot: V3, unit_axis: V3, angle_rad: f64) -> Self {
        let base = Self::from_box(b);
        Self::rotated_cached(base.center, base.half, pivot, unit_axis, angle_rad)
    }

    pub(crate) fn rotated_cached(
        base_center: V3,
        half: V3,
        pivot: V3,
        unit_axis: V3,
        angle_rad: f64,
    ) -> Self {
        let (sin, cos) = angle_rad.sin_cos();
        Self {
            center: pivot + rotate_vec_sc(base_center - pivot, unit_axis, sin, cos),
            half,
            axes: [
                rotate_vec_sc(V3::X, unit_axis, sin, cos),
                rotate_vec_sc(V3::Y, unit_axis, sin, cos),
                rotate_vec_sc(V3::Z, unit_axis, sin, cos),
            ],
        }
    }

    pub(crate) fn aabb(&self) -> Box3 {
        let ex = self.half.x.mul_add(
            self.axes[0].x.abs(),
            self.half
                .y
                .mul_add(self.axes[1].x.abs(), self.half.z * self.axes[2].x.abs()),
        );
        let ey = self.half.x.mul_add(
            self.axes[0].y.abs(),
            self.half
                .y
                .mul_add(self.axes[1].y.abs(), self.half.z * self.axes[2].y.abs()),
        );
        let ez = self.half.x.mul_add(
            self.axes[0].z.abs(),
            self.half
                .y
                .mul_add(self.axes[1].z.abs(), self.half.z * self.axes[2].z.abs()),
        );
        let ext = V3::new(ex, ey, ez);
        Box3 {
            low: self.center - ext,
            high: self.center + ext,
        }
    }

    fn radius_on(&self, unit_dir: V3) -> f64 {
        self.half.x.mul_add(
            self.axes[0].dot(unit_dir).abs(),
            self.half.y.mul_add(
                self.axes[1].dot(unit_dir).abs(),
                self.half.z * self.axes[2].dot(unit_dir).abs(),
            ),
        )
    }

    #[cfg(test)]
    pub(crate) fn penetration(&self, other: &Self, clearance: f64) -> Option<f64> {
        self.penetration_with_aabb(self.aabb(), other, other.aabb(), clearance)
    }

    pub(crate) fn penetration_with_aabb(
        &self,
        box_a: Box3,
        other: &Self,
        box_b: Box3,
        clearance: f64,
    ) -> Option<f64> {
        if box_a.high.x + clearance - box_b.low.x <= EPS
            || box_b.high.x + clearance - box_a.low.x <= EPS
            || box_a.high.y + clearance - box_b.low.y <= EPS
            || box_b.high.y + clearance - box_a.low.y <= EPS
            || box_a.high.z + clearance - box_b.low.z <= EPS
            || box_b.high.z + clearance - box_a.low.z <= EPS
        {
            return None;
        }
        let delta = other.center - self.center;
        let mut min_overlap = f64::INFINITY;
        let mut test_axis = |raw: V3| -> bool {
            let len_sq = raw.dot(raw);
            if len_sq <= 1e-18 {
                return true;
            }
            let u = raw * (1.0 / len_sq.sqrt());
            let dist = delta.dot(u).abs();
            let span = self.radius_on(u) + other.radius_on(u) + clearance;
            let overlap = span - dist;
            if overlap <= EPS {
                return false;
            }
            min_overlap = min_overlap.min(overlap);
            true
        };
        for a in self.axes {
            if !test_axis(a) {
                return None;
            }
        }
        for b in other.axes {
            if !test_axis(b) {
                return None;
            }
        }
        for a in self.axes {
            for b in other.axes {
                if !test_axis(a.cross(b)) {
                    return None;
                }
            }
        }
        (min_overlap.is_finite() && min_overlap > EPS).then_some(min_overlap)
    }
}

#[cfg(test)]
#[path = "assy.test.rs"]
mod tests;
