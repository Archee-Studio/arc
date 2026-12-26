use std::collections::BTreeSet;

use arc_design::Holds::{One, Plain, Record};
use arc_design::{Answer, Design, Engine, Fault, Finding, Node, Scale, Sign, Word, word};
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const HINT: &str = "dfa";
pub const ENGINE: Engine = Engine {
    name: "assembly",
    hint: HINT,
    words: WORDS,
    check,
};

pub const WORDS: &[Word] = &[
    word("min_essential_parts", Plain("number"), "essential parts"),
    word("min_efficiency", Plain("number"), "DFA efficiency floor"),
    word("max_unique_tools", Plain("number"), "max distinct tools"),
    word("max_flips", Plain("number"), "max 180-deg flips"),
    word("max_fasteners", Plain("number"), "max fastener count"),
    word(
        "operations",
        Record(&[
            word("id", Plain("text"), "id"),
            word(
                "role",
                One(&["essential", "fastener", "non_essential"]),
                "role",
            ),
            word("count", Plain("number"), "qty"),
            word("handling_time_s", Plain("number"), "handling s"),
            word("insertion_time_s", Plain("number"), "insertion s"),
            word(
                "symmetry",
                One(&["axisymmetric", "symmetric180", "symmetric90", "asymmetric"]),
                "symmetry",
            ),
            word("tool", Plain("text"), "tool"),
            word(
                "insertion_axis",
                One(&["pos_z", "neg_z", "pos_x", "neg_x", "pos_y", "neg_y"]),
                "axis",
            ),
            word(
                "keying",
                One(&["keyed", "symmetric_ok", "unkeyed_asymmetric"]),
                "keying",
            ),
        ]),
        "assembly operations",
    ),
    word(
        "tool_access",
        Record(&[
            word("id", Plain("text"), "id"),
            word("tool_dia_mm", Plain("length"), "tool dia"),
            word("access_dia_mm", Plain("length"), "access dia"),
            word("radial_margin_mm", Plain("length"), "radial margin"),
            word("tool_length_mm", Plain("length"), "tool length"),
            word("reach_depth_mm", Plain("length"), "reach depth"),
            word("cone_half_angle_deg", Plain("angle"), "cone angle"),
        ]),
        "tool-access clearance cones",
    ),
];

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DfaError {
    #[error("invalid DFA input for {0}: {1}")]
    InvalidInput(String, String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PartRole {
    Essential,
    Fastener,
    NonEssential,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PartSymmetry {
    Axisymmetric,
    Symmetric180,
    Symmetric90,
    #[default]
    Asymmetric,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InsertionAxis {
    #[default]
    PosZ,
    NegZ,
    PosX,
    NegX,
    PosY,
    NegY,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyingState {
    #[default]
    SymmetricOk,
    Keyed,
    UnkeyedAsymmetric,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AssemblyOperation {
    pub id: String,
    pub role: PartRole,
    pub count: u32,
    pub handling_time_s: f64,
    pub insertion_time_s: f64,
    #[serde(default)]
    pub symmetry: PartSymmetry,
    #[serde(default)]
    pub tool: Option<String>,
    #[serde(default)]
    pub insertion_axis: InsertionAxis,
    #[serde(default)]
    pub keying: KeyingState,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AssemblySpec {
    #[serde(default = "d_one")]
    pub min_essential_parts: u32,
    #[serde(default = "d_eff")]
    pub min_efficiency: f64,
    #[serde(default = "d_tools")]
    pub max_unique_tools: u32,
    #[serde(default = "d_one")]
    pub max_flips: u32,
    #[serde(default)]
    pub max_fasteners: Option<u32>,
    #[serde(default = "d_tp")]
    pub tool_change_penalty_s: f64,
    #[serde(default = "d_rp")]
    pub reorient_penalty_s: f64,
    #[serde(default = "d_fp")]
    pub flip_penalty_s: f64,
    #[serde(default)]
    pub operations: Vec<AssemblyOperation>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PokaYokeReport {
    pub audited_count: u32,
    pub unkeyed_parts: Vec<String>,
    pub pass: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GateStatus {
    Pass,
    Fail,
}

impl GateStatus {
    #[must_use]
    pub const fn is_pass(self) -> bool {
        matches!(self, Self::Pass)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AssemblyReport {
    pub total_parts: u32,
    pub min_essential_parts: u32,
    pub fastener_count: u32,
    pub fastener_ratio: f64,
    pub unique_tool_count: u32,
    pub reorientation_count: u32,
    pub flip_count: u32,
    pub base_time_s: f64,
    pub tool_penalty_s: f64,
    pub orientation_penalty_s: f64,
    pub total_assembly_time_s: f64,
    pub base_efficiency: f64,
    pub efficiency: f64,
    pub poka_yoke: PokaYokeReport,
    pub efficiency_status: GateStatus,
    pub unique_tools_status: GateStatus,
    pub flips_status: GateStatus,
    pub fasteners_status: GateStatus,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolAccessSpec {
    pub id: String,
    pub tool_dia_mm: f64,
    pub access_dia_mm: f64,
    pub radial_margin_mm: f64,
    #[serde(default)]
    pub tool_length_mm: Option<f64>,
    #[serde(default)]
    pub reach_depth_mm: f64,
    #[serde(default)]
    pub cone_half_angle_deg: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ToolAccessReport {
    pub id: String,
    pub required_dia_mm: f64,
    pub cone_entry_dia_mm: f64,
    pub radial_clearance_mm: f64,
    pub pass_clearance: bool,
    pub pass_reach: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DfaJob {
    #[serde(flatten)]
    assembly: AssemblySpec,
    #[serde(default)]
    tool_access: Vec<ToolAccessSpec>,
}

const fn d_one() -> u32 {
    1
}
const fn d_tools() -> u32 {
    3
}
const fn d_eff() -> f64 {
    0.20
}
const fn d_tp() -> f64 {
    2.5
}
const fn d_rp() -> f64 {
    3.0
}
const fn d_fp() -> f64 {
    5.0
}

const fn axis_vec(axis: InsertionAxis) -> [i8; 3] {
    match axis {
        InsertionAxis::PosZ => [0, 0, 1],
        InsertionAxis::NegZ => [0, 0, -1],
        InsertionAxis::PosX => [1, 0, 0],
        InsertionAxis::NegX => [-1, 0, 0],
        InsertionAxis::PosY => [0, 1, 0],
        InsertionAxis::NegY => [0, -1, 0],
    }
}

fn axis_dot(a: InsertionAxis, b: InsertionAxis) -> i8 {
    let [ax, ay, az] = axis_vec(a);
    let [bx, by, bz] = axis_vec(b);
    ax * bx + ay * by + az * bz
}

fn bad(id: &str, msg: &str) -> DfaError {
    DfaError::InvalidInput(id.to_owned(), msg.to_owned())
}
fn non_neg(id: &str, n: &str, v: f64) -> Result<(), DfaError> {
    (v.is_finite() && v >= 0.0)
        .then_some(())
        .ok_or_else(|| bad(id, &format!("{n} must be non-negative")))
}

pub fn audit_poka_yoke(ops: &[AssemblyOperation]) -> PokaYokeReport {
    let mut unkeyed_parts = Vec::new();
    let mut audited_count = 0_u32;
    for op in ops {
        if op.count == 0 {
            continue;
        }
        audited_count = audited_count.saturating_add(op.count);
        if op.symmetry == PartSymmetry::Asymmetric && op.keying != KeyingState::Keyed {
            unkeyed_parts.push(op.id.clone());
        }
    }
    let pass = unkeyed_parts.is_empty();
    PokaYokeReport {
        audited_count,
        unkeyed_parts,
        pass,
    }
}

pub fn evaluate_assembly(spec: &AssemblySpec) -> Result<AssemblyReport, DfaError> {
    non_neg("assembly", "min_efficiency", spec.min_efficiency)?;
    non_neg(
        "assembly",
        "tool_change_penalty_s",
        spec.tool_change_penalty_s,
    )?;
    non_neg("assembly", "reorient_penalty_s", spec.reorient_penalty_s)?;
    non_neg("assembly", "flip_penalty_s", spec.flip_penalty_s)?;
    if spec.operations.is_empty() {
        return Err(bad("assembly", "operations must not be empty"));
    }
    let (mut total_parts, mut fastener_count) = (0_u32, 0_u32);
    let (mut reorientation_count, mut flip_count) = (0_u32, 0_u32);
    let mut base_time_s = 0.0;
    let mut tools = BTreeSet::new();
    let mut prev: Option<InsertionAxis> = None;
    for op in &spec.operations {
        non_neg(&op.id, "handling_time_s", op.handling_time_s)?;
        non_neg(&op.id, "insertion_time_s", op.insertion_time_s)?;
        if op.count == 0 {
            continue;
        }
        total_parts = total_parts.saturating_add(op.count);
        if op.role == PartRole::Fastener {
            fastener_count = fastener_count.saturating_add(op.count);
        }
        if let Some(t) = op.tool.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            tools.insert(t.to_owned());
        }
        base_time_s += f64::from(op.count) * (op.handling_time_s + op.insertion_time_s);
        if let Some(last) = prev {
            match axis_dot(last, op.insertion_axis) {
                -1 => flip_count = flip_count.saturating_add(1),
                0 => reorientation_count = reorientation_count.saturating_add(1),
                _ => {}
            }
        }
        prev = Some(op.insertion_axis);
    }
    if total_parts == 0 || base_time_s <= 0.0 {
        return Err(bad("assembly", "total count and time must be positive"));
    }
    if spec.min_essential_parts > total_parts {
        return Err(bad("assembly", "min_essential_parts exceeds total_parts"));
    }
    let unique_tool_count = u32::try_from(tools.len()).unwrap_or(u32::MAX);
    let tool_penalty_s =
        f64::from(unique_tool_count.saturating_sub(1)) * spec.tool_change_penalty_s;
    let orientation_penalty_s = f64::from(reorientation_count) * spec.reorient_penalty_s
        + f64::from(flip_count) * spec.flip_penalty_s;
    let total_assembly_time_s = base_time_s + tool_penalty_s + orientation_penalty_s;
    let ideal = 3.0 * f64::from(spec.min_essential_parts);
    let efficiency = ideal / total_assembly_time_s;
    let poka_yoke = audit_poka_yoke(&spec.operations);
    Ok(AssemblyReport {
        total_parts,
        min_essential_parts: spec.min_essential_parts,
        fastener_count,
        fastener_ratio: f64::from(fastener_count) / f64::from(total_parts),
        unique_tool_count,
        reorientation_count,
        flip_count,
        base_time_s,
        tool_penalty_s,
        orientation_penalty_s,
        total_assembly_time_s,
        base_efficiency: ideal / base_time_s,
        efficiency,
        poka_yoke,
        efficiency_status: if efficiency >= spec.min_efficiency {
            GateStatus::Pass
        } else {
            GateStatus::Fail
        },
        unique_tools_status: if unique_tool_count <= spec.max_unique_tools {
            GateStatus::Pass
        } else {
            GateStatus::Fail
        },
        flips_status: if flip_count <= spec.max_flips {
            GateStatus::Pass
        } else {
            GateStatus::Fail
        },
        fasteners_status: if spec.max_fasteners.is_none_or(|l| fastener_count <= l) {
            GateStatus::Pass
        } else {
            GateStatus::Fail
        },
    })
}

pub fn check_tool_access(s: &ToolAccessSpec) -> Result<ToolAccessReport, DfaError> {
    non_neg(&s.id, "tool_dia_mm", s.tool_dia_mm)?;
    non_neg(&s.id, "access_dia_mm", s.access_dia_mm)?;
    non_neg(&s.id, "radial_margin_mm", s.radial_margin_mm)?;
    non_neg(&s.id, "reach_depth_mm", s.reach_depth_mm)?;
    if !s.cone_half_angle_deg.is_finite()
        || s.cone_half_angle_deg < 0.0
        || s.cone_half_angle_deg >= 90.0
    {
        return Err(bad(&s.id, "cone_half_angle_deg must be in [0, 90)"));
    }
    let required_dia_mm = s.tool_dia_mm + 2.0 * s.radial_margin_mm;
    let cone_entry_dia_mm =
        required_dia_mm + 2.0 * s.reach_depth_mm * s.cone_half_angle_deg.to_radians().tan();
    let pass_reach = match s.tool_length_mm {
        Some(len) => {
            non_neg(&s.id, "tool_length_mm", len)?;
            len >= s.reach_depth_mm
        }
        None => true,
    };
    Ok(ToolAccessReport {
        id: s.id.clone(),
        required_dia_mm,
        cone_entry_dia_mm,
        radial_clearance_mm: (s.access_dia_mm - s.tool_dia_mm) * 0.5,
        pass_clearance: s.access_dia_mm >= cone_entry_dia_mm,
        pass_reach,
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

fn run_node(node: &Node, answer: &mut Answer) -> Result<(), Fault> {
    let job: DfaJob = node.record(HINT, Scale::Millimetres)?;
    let fault = |e: DfaError| Fault {
        path: node.path.clone(),
        message: e.to_string(),
        fix: "correct the dfa record fields".to_owned(),
    };
    let p = &node.path;
    let before = answer.findings.len();
    if !job.assembly.operations.is_empty() {
        let r = evaluate_assembly(&job.assembly).map_err(fault)?;
        answer.findings.push(least(
            p,
            "dfa.efficiency",
            r.efficiency,
            job.assembly.min_efficiency,
            "",
            "Boothroyd-Dewhurst efficiency",
        ));
        answer.findings.push(
            Finding::most(
                p,
                "dfa.unique_tools",
                f64::from(r.unique_tool_count),
                f64::from(job.assembly.max_unique_tools),
                "",
            )
            .say("distinct tools"),
        );
        answer.findings.push(
            Finding::most(
                p,
                "dfa.flips",
                f64::from(r.flip_count),
                f64::from(job.assembly.max_flips),
                "",
            )
            .say("180-deg flip count"),
        );
        if let Some(lim) = job.assembly.max_fasteners {
            answer.findings.push(
                Finding::most(
                    p,
                    "dfa.fasteners",
                    f64::from(r.fastener_count),
                    f64::from(lim),
                    "",
                )
                .say("fastener count"),
            );
        }
        let n = u32::try_from(r.poka_yoke.unkeyed_parts.len()).unwrap_or(u32::MAX);
        let say = if n == 0 {
            "all asymmetric parts keyed".to_owned()
        } else {
            format!("unkeyed: {}", r.poka_yoke.unkeyed_parts.join(", "))
        };
        answer
            .findings
            .push(Finding::most(p, "dfa.poka_yoke", f64::from(n), 0.0, "").say(say));
    }
    for a in &job.tool_access {
        let r = check_tool_access(a).map_err(fault)?;
        answer.findings.push(least(
            p,
            &format!("tool_access.{}.clearance", r.id),
            a.access_dia_mm,
            r.cone_entry_dia_mm,
            "mm",
            "tool-access cone clearance",
        ));
        if let Some(len) = a.tool_length_mm {
            answer.findings.push(least(
                p,
                &format!("tool_access.{}.reach", r.id),
                len,
                a.reach_depth_mm,
                "mm",
                "tool reach depth",
            ));
        }
    }
    if answer.findings.len() == before {
        answer.skipped.push(format!("{p} has no dfa checks"));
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
#[path = "dfa.test.rs"]
mod tests;
