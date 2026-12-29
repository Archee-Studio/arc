use core::f64::consts::TAU;

use arc_kernel::geom::{ProfilePt, Transform3, Vec3};
use crate::front::syntax::{File, ItemKind};

use crate::mid::eval::env::EvalConfig;
use crate::mid::eval::kinematics::lower::{
    EvaluatedJoint, EvaluatedKinematics, EvaluatedPose, JointKindLower, extract_kinematics,
    sample_motion_poses,
};
use crate::mid::eval::solid_lower::{EvaluatedSolidScene, extract_solid_scene};
use crate::mid::eval::value::Value;

pub type SampledJointTrack = (usize, bool, Vec<f32>, Vec<f32>);

impl EvaluatedKinematics {
    pub const MOTION_STEPS: usize = 17;
    pub const MOTION_DURATION_S: f64 = 1.0;

    #[must_use]
    pub fn extract_best_scene(file: &File) -> Option<(EvaluatedSolidScene, Self)> {
        let cfg = EvalConfig::default();
        let mut best: Option<(usize, EvaluatedSolidScene, Self)> = None;
        for item in &file.items {
            let ItemKind::Part(p) = &item.kind else {
                continue;
            };
            let scene = extract_solid_scene(file, &p.name, &[], &cfg).unwrap_or_default();
            let kin = extract_kinematics(file, &p.name, &[], &cfg).unwrap_or_default();
            let score = scene.bodies.len().saturating_add(kin.joints.len());
            let replace = match &best {
                None => true,
                Some((prev, _, _)) => score > *prev,
            };
            if replace {
                best = Some((score, scene, kin));
            }
        }
        best.map(|(_, s, k)| (s, k))
    }

    #[must_use]
    pub fn match_joint_index(&self, body_name: &str) -> Option<usize> {
        let short = body_name.rsplit('.').next().unwrap_or(body_name);
        let stem = short.strip_suffix("_body").unwrap_or(short);
        if stem.is_empty() {
            return None;
        }
        if let Some(pos) = self
            .joints
            .iter()
            .position(|j| j.name == stem || j.name == short)
        {
            return Some(pos);
        }
        self.joints
            .iter()
            .position(|j| !j.name.is_empty() && (stem.contains(&j.name) || j.name.contains(stem)))
    }

    #[must_use]
    pub fn pose_for_joint(
        &self,
        base_pose: Transform3,
        joint_index: Option<usize>,
        frame: &EvaluatedPose,
    ) -> Transform3 {
        let Some(ji) = joint_index else {
            return base_pose;
        };
        let Some(joint) = self.joints.get(ji) else {
            return base_pose;
        };
        let val = frame.joint_values.get(&joint.name).copied().unwrap_or(0.0);
        let [ax, ay, az] = Self::normalize_vec3(joint.axis);
        let axis = Vec3::new(ax, ay, az);
        let base_t = base_pose.translation();
        match joint.kind {
            JointKindLower::Revolute | JointKindLower::Continuous | JointKindLower::Coupled => {
                Transform3::from_axis_angle(axis, val, base_t).unwrap_or(base_pose)
            }
            JointKindLower::Prismatic => {
                Transform3::from_translation(base_t + axis.scale(val)).unwrap_or(base_pose)
            }
            JointKindLower::Fixed | JointKindLower::Cylindrical | JointKindLower::Spherical => {
                base_pose
            }
        }
    }

    #[must_use]
    pub fn sample_joint_tracks(
        &self,
        node_joints: &[Option<usize>],
        node_translations: &[[f32; 3]],
        steps: usize,
    ) -> Option<Vec<SampledJointTrack>> {
        if self.joints.is_empty() {
            return None;
        }
        let frames = sample_motion_poses(self, steps);
        if frames.len() < 2 {
            return None;
        }
        let mut tracks = Vec::new();
        for (node_idx, ji_opt) in node_joints.iter().enumerate() {
            let Some(ji) = ji_opt else {
                continue;
            };
            let Some(joint) = self.joints.get(*ji) else {
                continue;
            };
            let base = node_translations
                .get(node_idx)
                .copied()
                .unwrap_or([0.0, 0.0, 0.0]);
            if let Some(track) = build_joint_track(node_idx, base, joint, &frames) {
                tracks.push(track);
            }
        }
        Some(tracks)
    }

    #[must_use]
    pub fn motion_driver_angle(&self, frame: &EvaluatedPose) -> f64 {
        let driver = self
            .joints
            .iter()
            .find(|j| matches!(j.kind, JointKindLower::Revolute | JointKindLower::Continuous));
        driver
            .and_then(|d| frame.joint_values.get(&d.name).copied())
            .unwrap_or(frame.t * TAU)
    }

    #[must_use]
    pub fn normalize_vec3(v: [f64; 3]) -> [f64; 3] {
        let [x, y, z] = v;
        let len = (x * x + y * y + z * z).sqrt();
        if len > 1e-12 && len.is_finite() {
            [x / len, y / len, z / len]
        } else {
            [0.0, 0.0, 1.0]
        }
    }

    #[must_use]
    pub fn value_to_f64(val: &Value) -> Option<f64> {
        match val {
            Value::Qty(q) | Value::Fitted { size: q, .. } => q.base.is_finite().then_some(q.base),
            Value::Int(n) => i32::try_from(*n)
                .ok()
                .map(f64::from)
                .or_else(|| n.to_string().parse::<f64>().ok().filter(|v| v.is_finite())),
            Value::Rational { num, den } if *den > 0 => {
                let nf = i32::try_from(*num)
                    .ok()
                    .map(f64::from)
                    .or_else(|| num.to_string().parse::<f64>().ok())?;
                let df = u32::try_from(*den)
                    .ok()
                    .map(f64::from)
                    .or_else(|| den.to_string().parse::<f64>().ok())?;
                let ratio = nf / df;
                ratio.is_finite().then_some(ratio)
            }
            _ => None,
        }
    }

    #[must_use]
    pub fn value_to_vec3(val: &Value) -> Option<[f64; 3]> {
        let items = val.as_list().ok()?;
        let [a, b, c] = items else {
            return None;
        };
        Some([
            Self::value_to_f64(a)?,
            Self::value_to_f64(b)?,
            Self::value_to_f64(c)?,
        ])
    }

    #[must_use]
    pub fn value_to_profile_pts(val: &Value) -> Option<Vec<ProfilePt>> {
        let items = val.as_list().ok()?;
        let mut pts = Vec::with_capacity(items.len());
        for item in items {
            let pair = item.as_list().ok()?;
            let [x, y] = pair else {
                return None;
            };
            pts.push(ProfilePt::sharp(
                Self::value_to_f64(x)?,
                Self::value_to_f64(y)?,
            ));
        }
        Some(pts)
    }

    #[must_use]
    pub fn f64_to_f32(v: f64) -> f32 {
        if !v.is_finite() {
            return 0.0;
        }
        let s = format!("{v:.7}");
        let out = s.parse::<f32>().unwrap_or(0.0);
        if !out.is_finite() || out == 0.0 {
            0.0
        } else {
            out
        }
    }
}

fn build_joint_track(
    node_idx: usize,
    base: [f32; 3],
    joint: &EvaluatedJoint,
    frames: &[EvaluatedPose],
) -> Option<(usize, bool, Vec<f32>, Vec<f32>)> {
    let [ax, ay, az] = EvaluatedKinematics::normalize_vec3(joint.axis);
    let [bx, by, bz] = base;
    let mut times_s = Vec::with_capacity(frames.len());
    let mut values = Vec::new();
    match joint.kind {
        JointKindLower::Revolute | JointKindLower::Continuous | JointKindLower::Coupled => {
            for f in frames {
                let ang = f.joint_values.get(&joint.name).copied().unwrap_or(0.0);
                let (s, c) = (0.5 * ang).sin_cos();
                times_s.push(EvaluatedKinematics::f64_to_f32(
                    f.t * EvaluatedKinematics::MOTION_DURATION_S,
                ));
                values.push(EvaluatedKinematics::f64_to_f32(ax * s));
                values.push(EvaluatedKinematics::f64_to_f32(ay * s));
                values.push(EvaluatedKinematics::f64_to_f32(az * s));
                values.push(EvaluatedKinematics::f64_to_f32(c));
            }
            Some((node_idx, true, times_s, values))
        }
        JointKindLower::Prismatic => {
            for f in frames {
                let disp = f.joint_values.get(&joint.name).copied().unwrap_or(0.0);
                times_s.push(EvaluatedKinematics::f64_to_f32(
                    f.t * EvaluatedKinematics::MOTION_DURATION_S,
                ));
                values.push(EvaluatedKinematics::f64_to_f32(f64::from(bx) + ax * disp));
                values.push(EvaluatedKinematics::f64_to_f32(f64::from(by) + ay * disp));
                values.push(EvaluatedKinematics::f64_to_f32(f64::from(bz) + az * disp));
            }
            Some((node_idx, false, times_s, values))
        }
        JointKindLower::Fixed | JointKindLower::Cylindrical | JointKindLower::Spherical => None,
    }
}

#[cfg(test)]
mod tests {
    use super::EvaluatedKinematics;
    use crate::mid::eval::kinematics::lower::{EvaluatedJoint, JointKindLower};
    use crate::mid::eval::value::Value;
    use crate::front::syntax::Span;
    use arc_kernel::units::Quantity;

    #[test]
    fn value_to_f64_guards_non_finite_and_large_ints() {
        assert_eq!(
            EvaluatedKinematics::value_to_f64(&Value::Int(3_000_000_000)),
            Some(3_000_000_000.0)
        );
        if let Ok(nan_q) = Quantity::dimensionless(f64::NAN) {
            assert_eq!(EvaluatedKinematics::value_to_f64(&Value::Qty(nan_q)), None);
        }
        if let Ok(inf_q) = Quantity::dimensionless(f64::INFINITY) {
            assert_eq!(EvaluatedKinematics::value_to_f64(&Value::Qty(inf_q)), None);
        }
        let kin = EvaluatedKinematics {
            joints: vec![EvaluatedJoint {
                name: String::new(),
                child: String::new(),
                host: String::new(),
                kind: JointKindLower::Revolute,
                axis: [0.0, 0.0, 1.0],
                range: None,
                ratio: None,
                torque_limit_nm: None,
                speed_limit_si: None,
                at: None,
                source_span: Span::EMPTY,
            }],
            couplings: Vec::new(),
            poses: Vec::new(),
        };
        assert_eq!(kin.match_joint_index("arm_body"), None);
        assert_eq!(kin.match_joint_index("_body"), None);
        assert_eq!(EvaluatedKinematics::f64_to_f32(1e40), 0.0);
        assert_eq!(EvaluatedKinematics::f64_to_f32(-0.0), 0.0);
        assert_eq!(EvaluatedKinematics::f64_to_f32(f64::NAN), 0.0);
    }
}
