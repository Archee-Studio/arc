pub(crate) mod runner;
pub(crate) mod xml;

use std::collections::{BTreeMap, BTreeSet};

use arc_compiler::air::Digest;
use arc_kernel::geom::Vec3;

use crate::error::SimError;
use crate::mujoco::xml::parse_xml;

pub const MUJOCO_SPEC_DOMAIN: &[u8] = b"arc.sim.mujoco.0.1.0\0";

const MUJOCO_MAX_TIMESTEP_S: f64 = 0.1;

#[derive(Debug, Clone, PartialEq)]
pub struct MujocoTargetSite {
    pub name: String,
    pub target_pos: Vec3,
    pub tolerance_m: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MujocoSimSpec {
    pub mjcf_xml: String,
    pub duration_s: f64,
    pub timestep_s: f64,
    pub gravity: Vec3,
    pub ctrl_targets: Vec<f64>,
    pub max_joint_torque_nm: f64,
    pub max_penetration_m: f64,
    pub target_sites: Vec<MujocoTargetSite>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MujocoPreflight {
    pub model_name: Option<String>,
    pub timestep_s: Option<f64>,
    pub body_count: usize,
    pub joint_count: usize,
    pub site_count: usize,
    pub tendon_count: usize,
    pub actuator_count: usize,
    pub geom_count: usize,
    pub body_names: Vec<String>,
    pub joint_names: Vec<String>,
    pub site_names: Vec<String>,
    pub tendon_names: Vec<String>,
    pub actuator_names: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MujocoSimReport {
    pub steps: u64,
    pub sim_time_s: f64,
    pub stable: bool,
    pub max_abs_torque_nm: f64,
    pub max_contact_force_n: f64,
    pub max_penetration_m: f64,
    pub final_qpos: Vec<f64>,
    pub site_positions: BTreeMap<String, Vec3>,
    pub passed: bool,
    pub violations: Vec<String>,
}

fn mjcf_err(detail: String) -> SimError {
    SimError::MjcfInvalid { detail }
}

fn record_name(
    set: &mut BTreeSet<String>,
    kind: &str,
    name: &str,
    line: usize,
) -> Result<(), SimError> {
    if name.trim().is_empty() {
        return Err(mjcf_err(format!("empty {kind} name at line {line}")));
    }
    if !set.insert(name.to_owned()) {
        return Err(mjcf_err(format!("duplicate {kind} name '{name}' at line {line}")));
    }
    Ok(())
}

fn check_ref(
    set: &BTreeSet<String>,
    kind: &str,
    name: &str,
    context: &str,
    line: usize,
) -> Result<(), SimError> {
    if !set.contains(name) {
        return Err(mjcf_err(format!(
            "{context} at line {line} references unknown {kind} '{name}'"
        )));
    }
    Ok(())
}

pub fn preflight_mjcf(xml: &str) -> Result<MujocoPreflight, SimError> {
    let doc = parse_xml(xml)?;
    if doc.roots.len() != 1 {
        return Err(mjcf_err(format!(
            "expected exactly 1 root element, got {}",
            doc.roots.len()
        )));
    }
    let root_idx = doc
        .roots
        .first()
        .copied()
        .ok_or_else(|| mjcf_err("missing root".to_owned()))?;
    let root = doc
        .nodes
        .get(root_idx)
        .ok_or_else(|| mjcf_err("missing root".to_owned()))?;
    if root.name != "mujoco" {
        return Err(mjcf_err(format!(
            "root element must be <mujoco>, got <{}>",
            root.name
        )));
    }
    let model_name = root.attrs.get("model").cloned();

    let mut has_worldbody = false;
    let mut timestep_s: Option<f64> = None;
    let mut body_count = 0_usize;
    let mut joint_count = 0_usize;
    let mut site_count = 0_usize;
    let mut tendon_count = 0_usize;
    let mut actuator_count = 0_usize;
    let mut geom_count = 0_usize;

    let mut bodies = BTreeSet::new();
    let mut joints = BTreeSet::new();
    let mut sites = BTreeSet::new();
    let mut tendons = BTreeSet::new();
    let mut actuators = BTreeSet::new();

    for (idx, node) in doc.nodes.iter().enumerate() {
        let in_tendon = doc.has_ancestor(idx, "tendon");
        let in_actuator = doc.has_ancestor(idx, "actuator");
        let in_equality = doc.has_ancestor(idx, "equality");
        let parent_name = doc.immediate_parent_name(idx);

        match node.name.as_str() {
            "worldbody" if parent_name == Some("mujoco") => has_worldbody = true,
            "option" if parent_name == Some("mujoco") => {
                if let Some(ts_raw) = node.attrs.get("timestep") {
                    let ts = ts_raw.parse::<f64>().map_err(|err| {
                        mjcf_err(format!(
                            "invalid <option timestep='{ts_raw}'> at line {}: {err}",
                            node.line
                        ))
                    })?;
                    if !ts.is_finite() || ts <= 0.0 || ts > MUJOCO_MAX_TIMESTEP_S {
                        return Err(mjcf_err(format!(
                            "invalid timestep {ts} at line {}: must be in (0, {MUJOCO_MAX_TIMESTEP_S}]",
                            node.line
                        )));
                    }
                    timestep_s = Some(ts);
                }
            }
            "body" => {
                body_count += 1;
                if let Some(name) = node.attrs.get("name") {
                    record_name(&mut bodies, "body", name, node.line)?;
                }
            }
            "joint" if !in_tendon && !in_equality => {
                joint_count += 1;
                if let Some(name) = node.attrs.get("name") {
                    record_name(&mut joints, "joint", name, node.line)?;
                }
            }
            "site" if !in_tendon && !in_equality => {
                site_count += 1;
                if let Some(name) = node.attrs.get("name") {
                    record_name(&mut sites, "site", name, node.line)?;
                }
            }
            "geom" if !in_tendon => geom_count += 1,
            "spatial" | "fixed" if in_tendon && parent_name == Some("tendon") => {
                tendon_count += 1;
                if let Some(name) = node.attrs.get("name") {
                    record_name(&mut tendons, "tendon", name, node.line)?;
                }
            }
            _ if in_actuator && parent_name == Some("actuator") => {
                actuator_count += 1;
                if let Some(name) = node.attrs.get("name") {
                    record_name(&mut actuators, "actuator", name, node.line)?;
                }
            }
            _ => {}
        }
    }

    if !has_worldbody {
        return Err(mjcf_err("missing required <worldbody> section".to_owned()));
    }

    for (idx, node) in doc.nodes.iter().enumerate() {
        let in_equality = doc.has_ancestor(idx, "equality");
        let in_tendon = doc.has_ancestor(idx, "tendon");
        let in_actuator = doc.has_ancestor(idx, "actuator");
        let parent_name = doc.immediate_parent_name(idx);

        if in_equality && parent_name == Some("equality") {
            let ctx = format!("<equality><{}>", node.name);
            for attr in ["site1", "site2"] {
                if let Some(r) = node.attrs.get(attr) {
                    check_ref(&sites, "site", r, &ctx, node.line)?;
                }
            }
            for attr in ["joint1", "joint2"] {
                if let Some(r) = node.attrs.get(attr) {
                    check_ref(&joints, "joint", r, &ctx, node.line)?;
                }
            }
            for attr in ["tendon1", "tendon2"] {
                if let Some(r) = node.attrs.get(attr) {
                    check_ref(&tendons, "tendon", r, &ctx, node.line)?;
                }
            }
            for attr in ["body1", "body2"] {
                if let Some(r) = node.attrs.get(attr)
                    && r != "world"
                {
                    check_ref(&bodies, "body", r, &ctx, node.line)?;
                }
            }
        }
        if in_tendon {
            if node.name == "site"
                && let Some(r) = node.attrs.get("site")
            {
                check_ref(&sites, "site", r, "<tendon><site>", node.line)?;
            }
            if node.name == "joint"
                && let Some(r) = node.attrs.get("joint")
            {
                check_ref(&joints, "joint", r, "<tendon><joint>", node.line)?;
            }
        }
        if in_actuator && parent_name == Some("actuator") {
            let ctx = format!("<actuator><{}>", node.name);
            if let Some(r) = node.attrs.get("joint") {
                check_ref(&joints, "joint", r, &ctx, node.line)?;
            }
            if let Some(r) = node.attrs.get("tendon") {
                check_ref(&tendons, "tendon", r, &ctx, node.line)?;
            }
            for attr in ["site", "cranksite"] {
                if let Some(r) = node.attrs.get(attr) {
                    check_ref(&sites, "site", r, &ctx, node.line)?;
                }
            }
        }
    }

    Ok(MujocoPreflight {
        model_name,
        timestep_s,
        body_count,
        joint_count,
        site_count,
        tendon_count,
        actuator_count,
        geom_count,
        body_names: bodies.into_iter().collect(),
        joint_names: joints.into_iter().collect(),
        site_names: sites.into_iter().collect(),
        tendon_names: tendons.into_iter().collect(),
        actuator_names: actuators.into_iter().collect(),
    })
}

impl MujocoSimSpec {
    pub fn validate(&self) -> Result<MujocoPreflight, SimError> {
        if !self.duration_s.is_finite() || self.duration_s <= 0.0 {
            return Err(SimError::InvalidSpec {
                field: "duration_s",
                detail: "must be finite and > 0".to_owned(),
            });
        }
        if !self.timestep_s.is_finite()
            || self.timestep_s <= 0.0
            || self.timestep_s > MUJOCO_MAX_TIMESTEP_S
        {
            return Err(SimError::InvalidSpec {
                field: "timestep_s",
                detail: format!("must be finite and in (0, {MUJOCO_MAX_TIMESTEP_S}]"),
            });
        }
        if self.duration_s < self.timestep_s {
            return Err(SimError::InvalidSpec {
                field: "duration_s",
                detail: "must be >= timestep_s".to_owned(),
            });
        }
        if !self.gravity.is_finite() {
            return Err(SimError::NonFinite { field: "gravity", value: self.gravity.z });
        }
        for &c in &self.ctrl_targets {
            if !c.is_finite() {
                return Err(SimError::NonFinite { field: "ctrl_targets", value: c });
            }
        }
        if !self.max_joint_torque_nm.is_finite() || self.max_joint_torque_nm < 0.0 {
            return Err(SimError::InvalidSpec {
                field: "max_joint_torque_nm",
                detail: "must be finite and >= 0".to_owned(),
            });
        }
        if !self.max_penetration_m.is_finite() || self.max_penetration_m < 0.0 {
            return Err(SimError::InvalidSpec {
                field: "max_penetration_m",
                detail: "must be finite and >= 0".to_owned(),
            });
        }
        let preflight = preflight_mjcf(&self.mjcf_xml)?;
        if self.ctrl_targets.len() > preflight.actuator_count {
            return Err(SimError::InvalidSpec {
                field: "ctrl_targets",
                detail: format!(
                    "provided {} control targets for {} actuator(s)",
                    self.ctrl_targets.len(),
                    preflight.actuator_count
                ),
            });
        }
        let known_sites: BTreeSet<&str> = preflight.site_names.iter().map(String::as_str).collect();
        for target in &self.target_sites {
            if target.name.is_empty() || target.name.contains([',', '\n', '\r', '\t']) {
                return Err(SimError::InvalidSpec {
                    field: "target_sites",
                    detail: format!("invalid site name '{}'", target.name),
                });
            }
            if !known_sites.contains(target.name.as_str()) {
                return Err(mjcf_err(format!(
                    "target site '{}' not declared in MJCF",
                    target.name
                )));
            }
            if !target.target_pos.is_finite() {
                return Err(SimError::NonFinite {
                    field: "target_pos",
                    value: target.target_pos.x,
                });
            }
            if !target.tolerance_m.is_finite() || target.tolerance_m < 0.0 {
                return Err(SimError::InvalidSpec {
                    field: "tolerance_m",
                    detail: format!("site '{}' tolerance must be finite and >= 0", target.name),
                });
            }
        }
        Ok(preflight)
    }
}

#[must_use]
pub fn digest_mujoco_spec(spec: &MujocoSimSpec) -> Digest {
    let mut h = blake3::Hasher::new();
    let _u0 = h.update(MUJOCO_SPEC_DOMAIN);
    let _u1 = h.update(spec.mjcf_xml.as_bytes());
    let _u2 = h.update(&spec.duration_s.to_le_bytes());
    let _u3 = h.update(&spec.timestep_s.to_le_bytes());
    for g in [spec.gravity.x, spec.gravity.y, spec.gravity.z] {
        let _u = h.update(&g.to_le_bytes());
    }
    for &c in &spec.ctrl_targets {
        let _u = h.update(&c.to_le_bytes());
    }
    let _u4 = h.update(&spec.max_joint_torque_nm.to_le_bytes());
    let _u5 = h.update(&spec.max_penetration_m.to_le_bytes());
    Digest(*h.finalize().as_bytes())
}

pub fn evaluate_mujoco_report(spec: &MujocoSimSpec, report: &mut MujocoSimReport) {
    let mut violations = Vec::new();
    if !report.stable {
        violations.push("simulation became unstable (non-finite state)".to_owned());
    }
    if !report.sim_time_s.is_finite() {
        violations.push("sim_time_s is non-finite".to_owned());
    }
    if !report.max_abs_torque_nm.is_finite() {
        violations.push("max_abs_torque_nm is non-finite".to_owned());
    } else if report.max_abs_torque_nm > spec.max_joint_torque_nm {
        violations.push(format!(
            "peak joint torque {:.4} Nm exceeds limit {:.4} Nm",
            report.max_abs_torque_nm, spec.max_joint_torque_nm
        ));
    }
    if !report.max_contact_force_n.is_finite() {
        violations.push("max_contact_force_n is non-finite".to_owned());
    }
    if !report.max_penetration_m.is_finite() {
        violations.push("max_penetration_m is non-finite".to_owned());
    } else if report.max_penetration_m > spec.max_penetration_m {
        violations.push(format!(
            "peak contact penetration {:.6} m exceeds limit {:.6} m",
            report.max_penetration_m, spec.max_penetration_m
        ));
    }
    if report.final_qpos.iter().any(|v| !v.is_finite()) {
        violations.push("final_qpos contains non-finite value".to_owned());
    }
    for target in &spec.target_sites {
        match report.site_positions.get(&target.name) {
            None => violations.push(format!("missing reported site '{}'", target.name)),
            Some(&pos) if !pos.is_finite() => {
                violations.push(format!("site '{}' position is non-finite", target.name));
            }
            Some(&pos) => {
                let dist = (pos - target.target_pos).norm();
                if dist > target.tolerance_m {
                    violations.push(format!(
                        "site '{}' missed target by {:.6} m (limit {:.6} m)",
                        target.name, dist, target.tolerance_m
                    ));
                }
            }
        }
    }
    report.passed = violations.is_empty();
    report.violations = violations;
}
