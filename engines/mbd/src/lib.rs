use arc_design::Holds::{One, Plain, Record};
use arc_design::{Answer, Design, Engine, Fault, Finding, Node, Scale, Sign, Word, word};
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const HINT: &str = "mbd";
pub const ENGINE: Engine = Engine {
    name: "dynamics",
    hint: HINT,
    words: WORDS,
    check,
};

pub const WORDS: &[Word] = &[
    word(
        "mobility",
        Record(&[
            word("space", One(&["planar", "spatial"]), "space"),
            word("links", Plain("number"), "links"),
            word("joints", Plain("list"), "joint kinds"),
            word("expected_dof", Plain("number"), "target DOF"),
        ]),
        "Grubler-Kutzbach mobility",
    ),
    word(
        "inertias",
        Record(&[
            word("id", Plain("text"), "id"),
            word("ixx", Plain("number"), "Ixx"),
            word("iyy", Plain("number"), "Iyy"),
            word("izz", Plain("number"), "Izz"),
            word("ixy", Plain("number"), "Ixy"),
            word("ixz", Plain("number"), "Ixz"),
            word("iyz", Plain("number"), "Iyz"),
        ]),
        "inertia tensor checks",
    ),
    word(
        "actuators",
        Record(&[
            word("id", Plain("text"), "id"),
            word("inertia_kg_m2", Plain("number"), "J"),
            word("alpha_rad_s2", Plain("number"), "alpha"),
            word("damping_nms_rad", Plain("number"), "damping"),
            word("omega_rad_s", Plain("number"), "omega"),
            word("load_torque_nm", Plain("number"), "load Nm"),
            word("rated_torque_nm", Plain("number"), "rated Nm"),
            word("rated_power_w", Plain("power"), "rated W"),
            word("safety_factor", Plain("number"), "SF"),
        ]),
        "actuator torque and power checks",
    ),
    word(
        "joint_limits",
        Record(&[
            word("id", Plain("text"), "id"),
            word("kind", One(&["revolute", "prismatic"]), "kind"),
            word("min_limit", Plain("number"), "min"),
            word("max_limit", Plain("number"), "max"),
            word("position", Plain("number"), "pos"),
            word("velocity", Plain("number"), "vel"),
            word("max_velocity", Plain("number"), "max vel"),
        ]),
        "joint range limits",
    ),
];

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum MbdError {
    #[error("invalid MBD input for {0}: {1}")]
    InvalidInput(String, String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MobilitySpace {
    Planar,
    Spatial,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JointKind {
    Fixed,
    Revolute,
    Prismatic,
    Helical,
    Cylindrical,
    Universal,
    Planar,
    Spherical,
}

impl JointKind {
    #[must_use]
    pub const fn dof(self) -> i64 {
        match self {
            Self::Fixed => 0,
            Self::Revolute | Self::Prismatic | Self::Helical => 1,
            Self::Cylindrical | Self::Universal => 2,
            Self::Planar | Self::Spherical => 3,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MobilityClass {
    Overconstrained,
    Structure,
    Mechanism,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MobilitySpec {
    pub space: MobilitySpace,
    pub links: u32,
    pub joints: Vec<JointKind>,
    #[serde(default)]
    pub expected_dof: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MobilityReport {
    pub mobility: i64,
    pub joint_dof_sum: i64,
    pub classification: MobilityClass,
    pub pass: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InertiaTensor {
    pub id: String,
    pub ixx: f64,
    pub iyy: f64,
    pub izz: f64,
    #[serde(default)]
    pub ixy: f64,
    #[serde(default)]
    pub ixz: f64,
    #[serde(default)]
    pub iyz: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct InertiaReport {
    pub id: String,
    pub principal: [f64; 3],
    pub triangle_margin: f64,
    pub positive_definite: bool,
    pub satisfies_triangle: bool,
    pub realizable: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActuatorSpec {
    pub id: String,
    pub inertia_kg_m2: f64,
    pub alpha_rad_s2: f64,
    #[serde(default)]
    pub damping_nms_rad: f64,
    pub omega_rad_s: f64,
    #[serde(default)]
    pub load_torque_nm: f64,
    pub rated_torque_nm: f64,
    pub rated_power_w: f64,
    #[serde(default = "d_sf")]
    pub safety_factor: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ActuatorReport {
    pub id: String,
    pub required_torque_nm: f64,
    pub required_power_w: f64,
    pub allowable_torque_nm: f64,
    pub allowable_power_w: f64,
    pub pass_torque: bool,
    pub pass_power: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LimitKind {
    Revolute,
    Prismatic,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JointLimitSpec {
    pub id: String,
    pub kind: LimitKind,
    pub min_limit: f64,
    pub max_limit: f64,
    pub position: f64,
    #[serde(default)]
    pub velocity: f64,
    #[serde(default)]
    pub max_velocity: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct JointLimitReport {
    pub id: String,
    pub margin_to_limit: f64,
    pub pass_range: bool,
    pub pass_velocity: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MbdJob {
    #[serde(default)]
    mobility: Option<MobilitySpec>,
    #[serde(default)]
    inertias: Vec<InertiaTensor>,
    #[serde(default)]
    actuators: Vec<ActuatorSpec>,
    #[serde(default)]
    joint_limits: Vec<JointLimitSpec>,
}

const fn d_sf() -> f64 {
    1.5
}
fn bad(id: &str, msg: &str) -> MbdError {
    MbdError::InvalidInput(id.to_owned(), msg.to_owned())
}
fn fin(id: &str, n: &str, v: f64) -> Result<(), MbdError> {
    v.is_finite()
        .then_some(())
        .ok_or_else(|| bad(id, &format!("{n} must be finite")))
}

pub fn check_mobility(s: &MobilitySpec) -> Result<MobilityReport, MbdError> {
    if s.links < 2 {
        return Err(bad("mobility", "links must be >= 2"));
    }
    let scale = match s.space {
        MobilitySpace::Planar => 3_i64,
        MobilitySpace::Spatial => 6_i64,
    };
    let jc = i64::try_from(s.joints.len())
        .map_err(|err| bad("mobility", &format!("too many joints: {err}")))?;
    let joint_dof_sum: i64 = s.joints.iter().map(|j| j.dof()).sum();
    let mobility = scale * (i64::from(s.links) - 1 - jc) + joint_dof_sum;
    let classification = if mobility < 0 {
        MobilityClass::Overconstrained
    } else if mobility == 0 {
        MobilityClass::Structure
    } else {
        MobilityClass::Mechanism
    };
    Ok(MobilityReport {
        mobility,
        joint_dof_sum,
        classification,
        pass: s.expected_dof.map_or(mobility >= 0, |t| mobility == t),
    })
}

fn mget(m: &[[f64; 3]; 3], r: usize, c: usize) -> f64 {
    m.get(r).and_then(|row| row.get(c)).copied().unwrap_or(0.0)
}
fn mset(m: &mut [[f64; 3]; 3], r: usize, c: usize, v: f64) {
    if let Some(el) = m.get_mut(r).and_then(|row| row.get_mut(c)) {
        *el = v;
    }
}

fn sym3_eigenvalues(mut a: [[f64; 3]; 3]) -> [f64; 3] {
    for _ in 0..48 {
        let (mut p, mut q, mut best) = (0_usize, 1_usize, 0.0);
        for (r, c) in [(0_usize, 1_usize), (0_usize, 2_usize), (1_usize, 2_usize)] {
            let v = mget(&a, r, c).abs();
            if v > best {
                (p, q, best) = (r, c, v);
            }
        }
        if best <= 1e-15 {
            break;
        }
        let (app, aqq, apq) = (mget(&a, p, p), mget(&a, q, q), mget(&a, p, q));
        let (s, c) = (0.5 * (2.0 * apq).atan2(aqq - app)).sin_cos();
        let k = 3 - p - q;
        let (akp, akq) = (mget(&a, k, p), mget(&a, k, q));
        let (np, nq) = (c * akp - s * akq, s * akp + c * akq);
        mset(&mut a, p, p, c * c * app - 2.0 * s * c * apq + s * s * aqq);
        mset(&mut a, q, q, s * s * app + 2.0 * s * c * apq + c * c * aqq);
        mset(&mut a, p, q, 0.0);
        mset(&mut a, q, p, 0.0);
        mset(&mut a, p, k, np);
        mset(&mut a, k, p, np);
        mset(&mut a, q, k, nq);
        mset(&mut a, k, q, nq);
    }
    let [[d0, _, _], [_, d1, _], [_, _, d2]] = a;
    let mut vals = [d0, d1, d2];
    vals.sort_by(f64::total_cmp);
    vals
}

pub fn check_inertia(t: &InertiaTensor) -> Result<InertiaReport, MbdError> {
    for (n, v) in [
        ("ixx", t.ixx),
        ("iyy", t.iyy),
        ("izz", t.izz),
        ("ixy", t.ixy),
        ("ixz", t.ixz),
        ("iyz", t.iyz),
    ] {
        fin(&t.id, n, v)?;
    }
    let principal = sym3_eigenvalues([
        [t.ixx, -t.ixy, -t.ixz],
        [-t.ixy, t.iyy, -t.iyz],
        [-t.ixz, -t.iyz, t.izz],
    ]);
    let [i1, i2, i3] = principal;
    let tol = 1e-9 * i3.abs().max(1.0);
    let positive_definite = i1 > 0.0;
    let triangle_margin = i1 + i2 - i3;
    let satisfies_triangle = triangle_margin >= -tol;
    Ok(InertiaReport {
        id: t.id.clone(),
        principal,
        triangle_margin,
        positive_definite,
        satisfies_triangle,
        realizable: positive_definite && satisfies_triangle,
    })
}

pub fn check_actuator(s: &ActuatorSpec) -> Result<ActuatorReport, MbdError> {
    for (n, v) in [
        ("inertia_kg_m2", s.inertia_kg_m2),
        ("alpha_rad_s2", s.alpha_rad_s2),
        ("damping_nms_rad", s.damping_nms_rad),
        ("omega_rad_s", s.omega_rad_s),
        ("load_torque_nm", s.load_torque_nm),
        ("rated_torque_nm", s.rated_torque_nm),
        ("rated_power_w", s.rated_power_w),
        ("safety_factor", s.safety_factor),
    ] {
        fin(&s.id, n, v)?;
    }
    if s.inertia_kg_m2 < 0.0
        || s.damping_nms_rad < 0.0
        || s.rated_torque_nm <= 0.0
        || s.rated_power_w <= 0.0
        || s.safety_factor < 1.0
    {
        return Err(bad(
            &s.id,
            "invalid inertia, damping, rating, or safety_factor",
        ));
    }
    let required_torque_nm =
        s.inertia_kg_m2 * s.alpha_rad_s2 + s.damping_nms_rad * s.omega_rad_s + s.load_torque_nm;
    let required_power_w = (required_torque_nm * s.omega_rad_s).abs();
    let allowable_torque_nm = s.rated_torque_nm / s.safety_factor;
    let allowable_power_w = s.rated_power_w / s.safety_factor;
    Ok(ActuatorReport {
        id: s.id.clone(),
        required_torque_nm,
        required_power_w,
        allowable_torque_nm,
        allowable_power_w,
        pass_torque: required_torque_nm.abs() <= allowable_torque_nm,
        pass_power: required_power_w <= allowable_power_w,
    })
}

pub fn check_joint_limit(s: &JointLimitSpec) -> Result<JointLimitReport, MbdError> {
    for (n, v) in [
        ("min_limit", s.min_limit),
        ("max_limit", s.max_limit),
        ("position", s.position),
        ("velocity", s.velocity),
    ] {
        fin(&s.id, n, v)?;
    }
    if s.min_limit > s.max_limit {
        return Err(bad(&s.id, "min_limit exceeds max_limit"));
    }
    let margin_to_limit = (s.position - s.min_limit).min(s.max_limit - s.position);
    let pass_velocity = match s.max_velocity {
        Some(mv) => {
            fin(&s.id, "max_velocity", mv)?;
            if mv < 0.0 {
                return Err(bad(&s.id, "max_velocity must be non-negative"));
            }
            s.velocity.abs() <= mv
        }
        None => true,
    };
    Ok(JointLimitReport {
        id: s.id.clone(),
        margin_to_limit,
        pass_range: margin_to_limit >= 0.0,
        pass_velocity,
    })
}

fn least(p: &str, c: &str, v: f64, l: f64, u: &'static str, s: &str) -> Finding {
    Finding {
        path: p.to_owned(),
        check: c.to_owned(),
        say: s.to_owned(),
        value: v,
        sign: Sign::Least,
        limit: l,
        unit: u,
        pass: v >= l,
    }
}

fn i64_f(v: i64) -> f64 {
    i32::try_from(v).map_or_else(|_| v.to_string().parse::<f64>().unwrap_or(0.0), f64::from)
}

fn run_node(node: &Node, answer: &mut Answer) -> Result<(), Fault> {
    let job: MbdJob = node.record(HINT, Scale::Metres)?;
    let fault = |e: MbdError| Fault {
        path: node.path.clone(),
        message: e.to_string(),
        fix: "correct the mbd record fields".to_owned(),
    };
    let p = &node.path;
    let before = answer.findings.len();
    if let Some(s) = &job.mobility {
        let r = check_mobility(s).map_err(fault)?;
        let (val, lim, sign, say) = match s.expected_dof {
            Some(t) => (
                i64_f((r.mobility - t).abs()),
                0.0,
                Sign::Most,
                format!("mobility {} vs target {t}", r.mobility),
            ),
            None => (
                i64_f(r.mobility),
                0.0,
                Sign::Least,
                "Grubler-Kutzbach mobility".to_owned(),
            ),
        };
        let pass = match sign {
            Sign::Most => val <= lim,
            Sign::Least => val >= lim,
        };
        answer.findings.push(Finding {
            path: p.clone(),
            check: "mobility.dof".to_owned(),
            say,
            value: val,
            sign,
            limit: lim,
            unit: "",
            pass,
        });
    }
    for t in &job.inertias {
        let r = check_inertia(t).map_err(fault)?;
        let [i1, _, i3] = r.principal;
        let tol = 1e-9 * i3.abs().max(1.0);
        answer.findings.push(least(
            p,
            &format!("inertia.{}.min_principal", r.id),
            i1,
            1e-12,
            "kg*m2",
            "min principal inertia",
        ));
        answer.findings.push(least(
            p,
            &format!("inertia.{}.triangle", r.id),
            r.triangle_margin,
            -tol,
            "kg*m2",
            "inertia triangle inequality",
        ));
    }
    for s in &job.actuators {
        let r = check_actuator(s).map_err(fault)?;
        answer.findings.push(
            Finding::most(
                p,
                &format!("actuator.{}.torque", r.id),
                r.required_torque_nm.abs(),
                r.allowable_torque_nm,
                "Nm",
            )
            .say("actuator torque demand"),
        );
        answer.findings.push(
            Finding::most(
                p,
                &format!("actuator.{}.power", r.id),
                r.required_power_w,
                r.allowable_power_w,
                "W",
            )
            .say("actuator power demand"),
        );
    }
    for s in &job.joint_limits {
        let r = check_joint_limit(s).map_err(fault)?;
        let (u, vu) = match s.kind {
            LimitKind::Revolute => ("rad", "rad/s"),
            LimitKind::Prismatic => ("m", "m/s"),
        };
        answer.findings.push(least(
            p,
            &format!("joint.{}.range", r.id),
            r.margin_to_limit,
            0.0,
            u,
            "joint limit margin",
        ));
        if let Some(mv) = s.max_velocity {
            answer.findings.push(
                Finding::most(
                    p,
                    &format!("joint.{}.velocity", r.id),
                    s.velocity.abs(),
                    mv,
                    vu,
                )
                .say("joint velocity limit"),
            );
        }
    }
    if answer.findings.len() == before {
        answer.skipped.push(format!("{p} has no mbd checks"));
    }
    Ok(())
}

fn check(design: &Design) -> Result<Answer, Fault> {
    let mut answer = Answer::default();
    for node in design.root.walk() {
        if node.fact(HINT).is_some() {
            run_node(node, &mut answer)?;
        }
    }
    Ok(answer)
}

#[cfg(test)]
#[path = "mbd.test.rs"]
mod tests;
