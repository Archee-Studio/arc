use core::f64::consts::TAU;
use std::collections::{BTreeMap, BTreeSet};

use arc_kernel::units::Dims;

use crate::mid::eval::error::EvalError;
use crate::mid::eval::kinematics::lower::{EvaluatedKinematics, EvaluatedPose, JointKindLower, JointLimit};
use crate::mid::eval::ops::lit::i64_to_f64;
use crate::mid::eval::rational::rational_to_f64;
use crate::mid::eval::value::Value;

#[must_use]
pub fn sample_motion_poses(kin: &EvaluatedKinematics, steps: usize) -> Vec<EvaluatedPose> {
    if steps == 0 {
        return Vec::new();
    }
    let slider_crank = kin
        .poses
        .iter()
        .find(|p| p.name == "slider_crank")
        .and_then(|p| {
            let r = *p.joint_values.get("crank_radius")?;
            let l = *p.joint_values.get("rod_length")?;
            if r > 0.0 && l > r {
                Some((r, l))
            } else {
                None
            }
        });
    let driven_names: BTreeSet<&str> = kin.couplings.iter().map(|c| c.driven.as_str()).collect();
    let driver_joint_name = kin
        .joints
        .iter()
        .find(|j| {
            matches!(j.kind, JointKindLower::Revolute | JointKindLower::Continuous)
                && !driven_names.contains(j.name.as_str())
        })
        .map(|j| j.name.as_str());

    let mut poses = Vec::with_capacity(steps);
    let denom = if steps > 1 {
        f64::from(u32::try_from(steps.saturating_sub(1)).unwrap_or(1))
    } else {
        1.0
    };

    for idx in 0..steps {
        let t = if steps <= 1 {
            0.0
        } else {
            f64::from(u32::try_from(idx).unwrap_or(0)) / denom
        };
        let mut joint_values = BTreeMap::new();

        for joint in &kin.joints {
            if driven_names.contains(joint.name.as_str()) {
                continue;
            }
            let val = match joint.kind {
                JointKindLower::Fixed | JointKindLower::Coupled => 0.0,
                JointKindLower::Revolute | JointKindLower::Continuous => {
                    if let Some(lim) = joint.range {
                        lim.lo + t * (lim.hi - lim.lo)
                    } else {
                        t * TAU
                    }
                }
                JointKindLower::Prismatic
                | JointKindLower::Cylindrical
                | JointKindLower::Spherical => {
                    if let Some(lim) = joint.range {
                        lim.lo + t * (lim.hi - lim.lo)
                    } else {
                        0.0
                    }
                }
            };
            let _ = joint_values.insert(joint.name.clone(), val);
        }

        if let (Some((r, l)), Some(dname)) = (slider_crank, driver_joint_name)
            && let Some(&theta) = joint_values.get(dname)
        {
            apply_slider_crank(kin, &driven_names, r, l, theta, &mut joint_values);
        }

        propagate_couplings(kin, &mut joint_values);

        poses.push(EvaluatedPose {
            name: format!("frame_{idx}"),
            t,
            joint_values,
        });
    }
    poses
}

fn apply_slider_crank(
    kin: &EvaluatedKinematics,
    driven_names: &BTreeSet<&str>,
    r: f64,
    l: f64,
    theta: f64,
    joint_values: &mut BTreeMap<String, f64>,
) {
    let sin_t = theta.sin();
    let cos_t = theta.cos();
    let ratio = (r * sin_t / l).clamp(-1.0, 1.0);
    let rod_angle = -ratio.asin();
    let piston_x = r * cos_t + (l * l - (r * sin_t) * (r * sin_t)).max(0.0).sqrt();
    let stroke_disp = (r + l) - piston_x;
    for joint in &kin.joints {
        if joint.kind == JointKindLower::Prismatic {
            let use_stroke = joint
                .range
                .is_some_and(|lim| (lim.lo - 0.0).abs() <= (lim.lo - (l - r)).abs());
            let pos = if use_stroke { stroke_disp } else { piston_x };
            let _ = joint_values.insert(joint.name.clone(), pos);
        } else if joint.name.contains("rod") && !driven_names.contains(joint.name.as_str()) {
            let _ = joint_values.insert(joint.name.clone(), rod_angle);
        }
    }
}

fn propagate_couplings(kin: &EvaluatedKinematics, joint_values: &mut BTreeMap<String, f64>) {
    for _ in 0..kin.couplings.len() {
        let mut changed = false;
        for coupling in &kin.couplings {
            if let Some(&driver_val) = joint_values.get(&coupling.driver) {
                let driven_val = driver_val * coupling.ratio.as_f64();
                let update = match joint_values.get(&coupling.driven) {
                    Some(&prev) => (prev - driven_val).abs() > 1e-15,
                    None => true,
                };
                if update {
                    let _ = joint_values.insert(coupling.driven.clone(), driven_val);
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
}

pub(crate) fn value_to_si_f64(val: &Value) -> Option<f64> {
    match val {
        Value::Qty(q) | Value::Fitted { size: q, .. } => Some(q.base),
        Value::Int(n) => i64_to_f64(*n).ok(),
        Value::Rational { num, den } => rational_to_f64(*num, *den).ok(),
        _ => None,
    }
}

pub(crate) fn value_to_vec3(val: &Value) -> Result<[f64; 3], EvalError> {
    let items = val.as_list()?;
    if let [a, b, c] = items {
        let x = value_to_si_f64(a).ok_or(EvalError::TypeMismatch {
            expected: "numeric vector element",
            actual: a.kind_name(),
        })?;
        let y = value_to_si_f64(b).ok_or(EvalError::TypeMismatch {
            expected: "numeric vector element",
            actual: b.kind_name(),
        })?;
        let z = value_to_si_f64(c).ok_or(EvalError::TypeMismatch {
            expected: "numeric vector element",
            actual: c.kind_name(),
        })?;
        return Ok([x, y, z]);
    }
    Err(EvalError::TypeMismatch {
        expected: "3-element vector [x, y, z]",
        actual: "list",
    })
}

pub(crate) fn value_to_limit(val: &Value) -> Result<JointLimit, EvalError> {
    match val {
        Value::Range { lo, hi, dims, .. } => Ok(JointLimit {
            lo: *lo,
            hi: *hi,
            dims: dims.unwrap_or(Dims::DIMENSIONLESS),
        }),
        Value::List(items) => {
            if let [a, b] = items.as_slice() {
                let (lo, lo_d) = value_to_si_and_dims(a)?;
                let (hi, hi_d) = value_to_si_and_dims(b)?;
                if lo_d != hi_d {
                    return Err(EvalError::Unit(arc_kernel::units::UnitError::DimensionMismatch {
                        expected: lo_d,
                        actual: hi_d,
                    }));
                }
                Ok(JointLimit {
                    lo,
                    hi,
                    dims: lo_d,
                })
            } else {
                Err(EvalError::TypeMismatch {
                    expected: "2-element range [lo, hi]",
                    actual: "list",
                })
            }
        }
        other => Err(EvalError::TypeMismatch {
            expected: "range or [lo, hi] list",
            actual: other.kind_name(),
        }),
    }
}

fn value_to_si_and_dims(val: &Value) -> Result<(f64, Dims), EvalError> {
    match val {
        Value::Qty(q) | Value::Fitted { size: q, .. } => Ok((q.base, q.dims)),
        Value::Int(n) => Ok((i64_to_f64(*n)?, Dims::DIMENSIONLESS)),
        Value::Rational { num, den } => Ok((rational_to_f64(*num, *den)?, Dims::DIMENSIONLESS)),
        other => Err(EvalError::TypeMismatch {
            expected: "quantity or number",
            actual: other.kind_name(),
        }),
    }
}
