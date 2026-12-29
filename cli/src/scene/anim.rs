use core::f64::consts::{PI, TAU};

use arc_eval::{
    EvaluatedJoint, EvaluatedKinematics, EvaluatedPose, JointKindLower, Value, sample_motion_poses,
};
use arc_geom::{ProfilePt, Transform3, Vec3};
use arc_mcad::{
    AnimChannelKind, AnimClip, AnimTrack, GlbNodePart, SurfaceFinish, build_explode_clip,
    build_spin_track,
};

pub(crate) const MOTION_STEPS: usize = 17;
pub(crate) const MOTION_DURATION_S: f64 = 1.0;

pub(crate) fn pose_for_joint(
    base_pose: Transform3,
    joint_index: Option<usize>,
    kin: &EvaluatedKinematics,
    frame: &EvaluatedPose,
) -> Transform3 {
    let Some(ji) = joint_index else {
        return base_pose;
    };
    let Some(joint) = kin.joints.get(ji) else {
        return base_pose;
    };
    let val = frame.joint_values.get(&joint.name).copied().unwrap_or(0.0);
    let ax_raw = normalize_vec3(joint.axis);
    let axis = Vec3::new(ax_raw[0], ax_raw[1], ax_raw[2]);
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

pub(crate) fn build_motion_clip_from_joints(
    node_joints: &[Option<usize>],
    node_translations: &[[f32; 3]],
    kin: &EvaluatedKinematics,
) -> Option<AnimClip> {
    if kin.joints.is_empty() {
        return None;
    }
    let frames = sample_motion_poses(kin, MOTION_STEPS);
    if frames.len() < 2 {
        return None;
    }
    let mut tracks = Vec::new();
    for (node_idx, ji_opt) in node_joints.iter().enumerate() {
        let Some(ji) = ji_opt else {
            continue;
        };
        let Some(joint) = kin.joints.get(*ji) else {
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
    if tracks.is_empty() {
        tracks.push(build_spin_track(0, [0.0, 0.0, 1.0], f64_to_f32(TAU), 1.0, 16));
    }
    Some(AnimClip {
        name: "motion".to_owned(),
        tracks,
    })
}

fn build_joint_track(
    node_idx: usize,
    base: [f32; 3],
    joint: &EvaluatedJoint,
    frames: &[EvaluatedPose],
) -> Option<AnimTrack> {
    let ax = normalize_vec3(joint.axis);
    let mut times_s = Vec::with_capacity(frames.len());
    let mut values = Vec::new();
    match joint.kind {
        JointKindLower::Revolute | JointKindLower::Continuous | JointKindLower::Coupled => {
            for f in frames {
                let ang = f.joint_values.get(&joint.name).copied().unwrap_or(0.0);
                let (s, c) = (0.5 * ang).sin_cos();
                times_s.push(f64_to_f32(f.t * MOTION_DURATION_S));
                values.push(f64_to_f32(ax[0] * s));
                values.push(f64_to_f32(ax[1] * s));
                values.push(f64_to_f32(ax[2] * s));
                values.push(f64_to_f32(c));
            }
            Some(AnimTrack {
                node_index: node_idx,
                kind: AnimChannelKind::Rotation,
                times_s,
                values,
            })
        }
        JointKindLower::Prismatic => {
            for f in frames {
                let disp = f.joint_values.get(&joint.name).copied().unwrap_or(0.0);
                times_s.push(f64_to_f32(f.t * MOTION_DURATION_S));
                values.push(f64_to_f32(f64::from(base[0]) + ax[0] * disp));
                values.push(f64_to_f32(f64::from(base[1]) + ax[1] * disp));
                values.push(f64_to_f32(f64::from(base[2]) + ax[2] * disp));
            }
            Some(AnimTrack {
                node_index: node_idx,
                kind: AnimChannelKind::Translation,
                times_s,
                values,
            })
        }
        JointKindLower::Fixed | JointKindLower::Cylindrical | JointKindLower::Spherical => None,
    }
}

pub(crate) fn make_explode_clip(nodes: &[GlbNodePart<'_>]) -> AnimClip {
    let mut dirs = Vec::with_capacity(nodes.len());
    let mut dists = Vec::with_capacity(nodes.len());
    let n_f = f64::from(u32::try_from(nodes.len().max(1)).unwrap_or(1));
    for idx in 0..nodes.len() {
        let ang = TAU * (f64::from(u32::try_from(idx).unwrap_or(0)) / n_f);
        dirs.push([f64_to_f32(ang.cos()), f64_to_f32(ang.sin()), 0.25]);
        dists.push(0.08 * f64_to_f32(f64::from(u32::try_from(idx + 1).unwrap_or(1))));
    }
    build_explode_clip(nodes, &dirs, &dists, 1.0)
}

pub(crate) fn match_joint_index(body_name: &str, joints: &[EvaluatedJoint]) -> Option<usize> {
    let short = body_name.rsplit('.').next().unwrap_or(body_name);
    let stem = short.strip_suffix("_body").unwrap_or(short);
    if stem.is_empty() {
        return None;
    }
    if let Some(pos) = joints.iter().position(|j| j.name == stem || j.name == short) {
        return Some(pos);
    }
    joints
        .iter()
        .position(|j| !j.name.is_empty() && (stem.contains(&j.name) || j.name.contains(stem)))
}

pub(crate) fn axis_orientation(axis: Option<[f64; 3]>) -> Transform3 {
    let Some(raw) = axis else {
        return Transform3::IDENTITY;
    };
    let n = normalize_vec3(raw);
    let target = Vec3::new(n[0], n[1], n[2]);
    let dot = Vec3::UNIT_Z.dot(target).clamp(-1.0, 1.0);
    if dot > 0.9999 {
        return Transform3::IDENTITY;
    }
    if dot < -0.9999 {
        return Transform3::from_axis_angle(Vec3::UNIT_X, PI, Vec3::ZERO)
            .unwrap_or(Transform3::IDENTITY);
    }
    if let Ok(u) = Vec3::UNIT_Z.cross(target).try_normalize() {
        return Transform3::from_axis_angle(u, dot.acos(), Vec3::ZERO)
            .unwrap_or(Transform3::IDENTITY);
    }
    Transform3::IDENTITY
}

pub(crate) fn normalize_vec3(v: [f64; 3]) -> [f64; 3] {
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if len > 1e-12 && len.is_finite() {
        [v[0] / len, v[1] / len, v[2] / len]
    } else {
        [0.0, 0.0, 1.0]
    }
}

pub(crate) fn parse_surface_finish(raw: Option<&str>) -> Option<SurfaceFinish> {
    match raw?.trim().to_ascii_lowercase().as_str() {
        "as_cast" | "ascast" | "cast" => Some(SurfaceFinish::AsCast),
        "machined" | "ground" | "turned" | "milled" => Some(SurfaceFinish::Machined),
        "brushed" => Some(SurfaceFinish::Brushed),
        "black_oxide" | "blackoxide" | "oxide" => Some(SurfaceFinish::BlackOxide),
        "heat_tint" | "heattint" => Some(SurfaceFinish::HeatTint),
        "anodized" => Some(SurfaceFinish::Anodized),
        "bead_blasted" | "beadblasted" => Some(SurfaceFinish::BeadBlasted),
        "matte" => Some(SurfaceFinish::Matte),
        "glossy" => Some(SurfaceFinish::Glossy),
        _ => None,
    }
}

pub(crate) fn value_to_f64(val: &Value) -> Option<f64> {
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

pub(crate) fn value_to_vec3(val: &Value) -> Option<[f64; 3]> {
    let items = val.as_list().ok()?;
    let [a, b, c] = items else {
        return None;
    };
    Some([value_to_f64(a)?, value_to_f64(b)?, value_to_f64(c)?])
}

pub(crate) fn value_to_profile_pts(val: &Value) -> Option<Vec<ProfilePt>> {
    let items = val.as_list().ok()?;
    let mut pts = Vec::with_capacity(items.len());
    for item in items {
        let pair = item.as_list().ok()?;
        let [x, y] = pair else {
            return None;
        };
        pts.push(ProfilePt::sharp(value_to_f64(x)?, value_to_f64(y)?));
    }
    Some(pts)
}

pub(crate) fn sanitize_name(raw: &str, fallback: &str, idx: usize) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        format!("{fallback}_{idx}")
    } else {
        trimmed.to_owned()
    }
}

pub(crate) fn f64_to_f32(v: f64) -> f32 {
    if !v.is_finite() {
        return 0.0;
    }
    let s = format!("{v:.7}");
    let out = s.parse::<f32>().unwrap_or(0.0);
    if !out.is_finite() || out == 0.0 { 0.0 } else { out }
}

#[cfg(test)]
mod tests {
    use super::{f64_to_f32, match_joint_index, value_to_f64};
    use arc_eval::{EvaluatedJoint, JointKindLower, Value};
    use arc_syntax::Span;
    use arc_units::Quantity;

    #[test]
    fn value_to_f64_guards_non_finite_and_large_ints() {
        assert_eq!(value_to_f64(&Value::Int(3_000_000_000)), Some(3_000_000_000.0));
        if let Ok(nan_q) = Quantity::dimensionless(f64::NAN) {
            assert_eq!(value_to_f64(&Value::Qty(nan_q)), None);
        }
        if let Ok(inf_q) = Quantity::dimensionless(f64::INFINITY) {
            assert_eq!(value_to_f64(&Value::Qty(inf_q)), None);
        }
        let j = EvaluatedJoint {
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
        };
        assert_eq!(match_joint_index("arm_body", &[j]), None);
        assert_eq!(f64_to_f32(1e40), 0.0);
        assert_eq!(f64_to_f32(-0.0), 0.0);
        assert_eq!(f64_to_f32(f64::NAN), 0.0);
    }
}
