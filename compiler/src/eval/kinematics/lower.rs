use std::collections::BTreeMap;

use crate::syntax::{Expr, File, JoinOption, PartDecl, PartMember, Span, parse};
use arc_kernel::units::Dims;

use crate::eval::env::{EvalConfig, Scope};
use crate::eval::error::EvalError;
use crate::eval::engine::expr::Evaluator;
use crate::eval::engine::part;
use crate::eval::kinematics::sample::{value_to_limit, value_to_si_f64, value_to_vec3};
use crate::eval::rational::rational_to_f64;
use crate::eval::value::{EvaluatedPart, Value};

pub use crate::eval::kinematics::sample::sample_motion_poses;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JointKindLower {
    Fixed,
    Revolute,
    Prismatic,
    Continuous,
    Cylindrical,
    Spherical,
    Coupled,
}

impl JointKindLower {
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "fixed" => Some(Self::Fixed),
            "revolute" => Some(Self::Revolute),
            "prismatic" => Some(Self::Prismatic),
            "continuous" => Some(Self::Continuous),
            "cylindrical" => Some(Self::Cylindrical),
            "spherical" => Some(Self::Spherical),
            "coupled" => Some(Self::Coupled),
            _ => None,
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Fixed => "fixed",
            Self::Revolute => "revolute",
            Self::Prismatic => "prismatic",
            Self::Continuous => "continuous",
            Self::Cylindrical => "cylindrical",
            Self::Spherical => "spherical",
            Self::Coupled => "coupled",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExactRatio {
    pub num: i64,
    pub den: u64,
}

impl ExactRatio {
    #[must_use]
    pub fn as_f64(self) -> f64 {
        rational_to_f64(self.num, self.den).unwrap_or(0.0)
    }

    pub fn from_value(val: &Value) -> Result<Self, EvalError> {
        match val {
            Value::Rational { num, den } => Ok(Self {
                num: *num,
                den: *den,
            }),
            Value::Int(n) => Ok(Self { num: *n, den: 1 }),
            _ => Err(EvalError::TypeMismatch {
                expected: "rational or int",
                actual: val.kind_name(),
            }),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct JointLimit {
    pub lo: f64,
    pub hi: f64,
    pub dims: Dims,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EvaluatedJoint {
    pub name: String,
    pub child: String,
    pub host: String,
    pub kind: JointKindLower,
    pub axis: [f64; 3],
    pub range: Option<JointLimit>,
    pub ratio: Option<ExactRatio>,
    pub torque_limit_nm: Option<f64>,
    pub speed_limit_si: Option<f64>,
    pub at: Option<[f64; 3]>,
    pub source_span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvaluatedCoupling {
    pub name: String,
    pub driver: String,
    pub driven: String,
    pub ratio: ExactRatio,
    pub source_span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EvaluatedPose {
    pub name: String,
    pub t: f64,
    pub joint_values: BTreeMap<String, f64>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct EvaluatedKinematics {
    pub joints: Vec<EvaluatedJoint>,
    pub couplings: Vec<EvaluatedCoupling>,
    pub poses: Vec<EvaluatedPose>,
}

pub fn extract_kinematics_from_source(
    source: &str,
    root_part: &str,
    args: &[Value],
    config: &EvalConfig,
) -> Result<EvaluatedKinematics, EvalError> {
    let parsed = parse(source);
    if let Some(first_err) = parsed.errors.first() {
        return Err(EvalError::Parse {
            message: first_err.message.clone(),
        });
    }
    extract_kinematics(&parsed.file, root_part, args, config)
}

pub fn extract_kinematics(
    file: &File,
    root_part: &str,
    args: &[Value],
    config: &EvalConfig,
) -> Result<EvaluatedKinematics, EvalError> {
    let mut evaluator = Evaluator::new(file, *config);
    let Some((home, decl)) = evaluator.find_part(0, root_part) else {
        return Err(EvalError::UnknownPart {
            name: root_part.to_owned(),
        });
    };
    let root_path = root_part.to_ascii_lowercase();
    let root_scope = Scope::root(root_path.clone());
    let evaluated = part::eval_part_instance(
        &mut evaluator,
        &root_scope,
        home,
        &decl,
        root_path,
        0,
        args.iter().cloned().map(Some).collect(),
    )?;
    let mut kin = EvaluatedKinematics::default();
    collect_part_kinematics(&mut evaluator, &decl, &evaluated, &mut kin)?;
    Ok(kin)
}

fn collect_part_kinematics(
    evaluator: &mut Evaluator,
    decl: &PartDecl,
    part: &EvaluatedPart,
    kin: &mut EvaluatedKinematics,
) -> Result<(), EvalError> {
    let mut scope = Scope::root(part.path.clone());
    for (k, v) in &part.fields {
        let _ = scope.locals.insert(k.clone(), v.clone());
    }
    collect_member_kinematics(evaluator, &decl.members, part, &mut scope, kin)?;

    let mut has_slider_crank_pose = kin.poses.iter().any(|p| p.name == "slider_crank");
    for (name, val) in &part.fields {
        if let Value::PartInstance(rec) = val {
            if rec.part_name.eq_ignore_ascii_case("pose") {
                if name == "slider_crank" {
                    has_slider_crank_pose = true;
                }
                kin.poses.push(extract_pose_record(name.clone(), rec));
            } else if rec.part_name.eq_ignore_ascii_case("motion")
                && let Some(Value::List(frames)) = rec.fields.get("poses")
            {
                for (idx, frame) in frames.iter().enumerate() {
                    if let Value::PartInstance(fp) = frame {
                        kin.poses
                            .push(extract_pose_record(format!("{name}_{idx}"), fp));
                    }
                }
            }
        }
    }

    if !has_slider_crank_pose
        && let (Some(cr), Some(rl)) = (
            part.fields.get("crank_radius").and_then(value_to_si_f64),
            part.fields.get("rod_length").and_then(value_to_si_f64),
        )
    {
        let mut jv = BTreeMap::new();
        let _ = jv.insert("crank_radius".to_owned(), cr);
        let _ = jv.insert("rod_length".to_owned(), rl);
        kin.poses.push(EvaluatedPose {
            name: "slider_crank".to_owned(),
            t: 0.0,
            joint_values: jv,
        });
    }

    for child in part.children.values() {
        if let Some((_, child_decl)) = evaluator.find_part(0, &child.part_name) {
            collect_part_kinematics(evaluator, &child_decl, child, kin)?;
        }
    }
    Ok(())
}

fn extract_pose_record(name: String, rec: &EvaluatedPart) -> EvaluatedPose {
    let mut joint_values = BTreeMap::new();
    let mut t = 0.0_f64;
    for (fk, fv) in &rec.fields {
        if fk == "t" {
            if let Some(num) = value_to_si_f64(fv) {
                t = num;
            }
        } else if let Some(num) = value_to_si_f64(fv) {
            let _ = joint_values.insert(fk.clone(), num);
        }
    }
    EvaluatedPose {
        name,
        t,
        joint_values,
    }
}

fn collect_member_kinematics(
    evaluator: &mut Evaluator,
    members: &[PartMember],
    part: &EvaluatedPart,
    scope: &mut Scope,
    kin: &mut EvaluatedKinematics,
) -> Result<(), EvalError> {
    for member in members {
        match member {
            PartMember::Attributed { member: inner, .. } => {
                collect_member_kinematics(
                    evaluator,
                    core::slice::from_ref(inner.as_ref()),
                    part,
                    scope,
                    kin,
                )?;
            }
            PartMember::If {
                cond,
                then_members,
                else_members,
                ..
            } => {
                let taken = evaluator.eval_expr(scope, cond)?.as_bool()?;
                let branch = if taken { then_members } else { else_members };
                collect_member_kinematics(evaluator, branch, part, scope, kin)?;
            }
            PartMember::Join {
                targets,
                hosts,
                options,
                entries,
                span,
                ..
            } => {
                let host_label = hosts.first().map_or_else(|| part.path.clone(), expr_label);
                if !entries.is_empty() {
                    for entry in entries {
                        let child_label = expr_label(&entry.target);
                        push_joint(
                            evaluator,
                            scope,
                            &child_label,
                            &host_label,
                            &entry.options,
                            entry.span,
                            kin,
                        )?;
                    }
                } else {
                    for target in targets {
                        let child_label = expr_label(target);
                        push_joint(
                            evaluator,
                            scope,
                            &child_label,
                            &host_label,
                            options,
                            *span,
                            kin,
                        )?;
                    }
                }
            }
            _ => {}
        }
    }
    Ok(())
}

fn push_joint(
    evaluator: &mut Evaluator,
    scope: &mut Scope,
    child: &str,
    host: &str,
    options: &[JoinOption],
    span: Span,
    kin: &mut EvaluatedKinematics,
) -> Result<(), EvalError> {
    let mut kind = JointKindLower::Fixed;
    let mut axis = [0.0, 0.0, 1.0];
    let mut range: Option<JointLimit> = None;
    let mut ratio: Option<ExactRatio> = None;
    let mut torque_limit_nm: Option<f64> = None;
    let mut speed_limit_si: Option<f64> = None;
    let mut at: Option<[f64; 3]> = None;

    for opt in options {
        let val = evaluator.eval_expr(scope, &opt.value)?;
        match opt.name.as_str() {
            "kind" => {
                let text = match &val {
                    Value::Text(s) | Value::Variant(s) => s.as_str(),
                    other => {
                        return Err(EvalError::TypeMismatch {
                            expected: "joint kind text or variant",
                            actual: other.kind_name(),
                        });
                    }
                };
                kind = JointKindLower::parse(text).ok_or(EvalError::TypeMismatch {
                    expected: "known joint kind",
                    actual: "unknown text",
                })?;
            }
            "axis" => {
                axis = value_to_vec3(&val)?;
            }
            "at" => {
                if val.as_list().is_ok() {
                    at = Some(value_to_vec3(&val)?);
                }
            }
            "range" => {
                range = Some(value_to_limit(&val)?);
            }
            "ratio" => {
                ratio = Some(ExactRatio::from_value(&val)?);
            }
            "torque_limit" => {
                torque_limit_nm = value_to_si_f64(&val);
            }
            "speed_limit" => {
                speed_limit_si = value_to_si_f64(&val);
            }
            _ => {}
        }
    }

    let name = strip_anchor(child).to_owned();
    if let Some(r) = ratio {
        kin.couplings.push(EvaluatedCoupling {
            name: name.clone(),
            driver: strip_anchor(host).to_owned(),
            driven: name.clone(),
            ratio: r,
            source_span: span,
        });
    }

    kin.joints.push(EvaluatedJoint {
        name,
        child: child.to_owned(),
        host: host.to_owned(),
        kind,
        axis,
        range,
        ratio,
        torque_limit_nm,
        speed_limit_si,
        at,
        source_span: span,
    });
    Ok(())
}

fn strip_anchor(label: &str) -> &str {
    match label.split_once('#') {
        Some((base, _)) => base,
        None => label,
    }
}

pub(crate) fn expr_label(expr: &Expr) -> String {
    match expr {
        Expr::Ident { name, .. } => name.clone(),
        Expr::Anchor { target, anchor, .. } => format!("{}#{anchor}", expr_label(target)),
        Expr::Field { target, name, .. } => format!("{}.{name}", expr_label(target)),
        Expr::Index { target, index, .. } => match index.as_ref() {
            Expr::Int { raw, .. } => format!("{}[{raw}]", expr_label(target)),
            _ => String::new(),
        },
        Expr::Call { callee, .. } => expr_label(callee),
        Expr::Paren { inner, .. } => expr_label(inner),
        Expr::SelfRef { .. } => "self".to_owned(),
        _ => String::new(),
    }
}
