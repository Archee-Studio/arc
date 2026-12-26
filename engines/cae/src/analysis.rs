use std::collections::{BTreeMap, BTreeSet};

use arc_design::{Answer, Finding};

use crate::error::CaeError;
use crate::parts::{Dof, Frame, Id};
use crate::solver::frame::{FrameSolution, solve_frame_refined};

const MAX_ELEMENTS: u32 = 32;
const MAX_MEMBERS: usize = 200;
const RESERVED_MEMBER: &str = "max";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options {
    pub elements_per_member: u32,
    pub equilibrium_tol: f64,
    pub refine_tol_deflection: f64,
    pub refine_tol_stress: f64,
    pub safety_factor: Option<f64>,
    pub deflection_limit_mm: Option<f64>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            elements_per_member: 16,
            equilibrium_tol: 1e-3,
            refine_tol_deflection: 0.01,
            refine_tol_stress: 0.02,
            safety_factor: None,
            deflection_limit_mm: None,
        }
    }
}

impl Options {
    pub fn validate(&self) -> Result<(), CaeError> {
        if self.elements_per_member < 1 || self.elements_per_member > MAX_ELEMENTS {
            return Err(CaeError::Validation(format!(
                "elements_per_member must be 1..={MAX_ELEMENTS}"
            )));
        }
        for (name, value) in [
            ("equilibrium_tol", self.equilibrium_tol),
            ("refine_tol_deflection", self.refine_tol_deflection),
            ("refine_tol_stress", self.refine_tol_stress),
        ] {
            if !value.is_finite() || value <= 0.0 {
                return Err(CaeError::Validation(format!("{name} must be positive")));
            }
        }
        if let Some(sf) = self.safety_factor
            && (!sf.is_finite() || sf <= 0.0)
        {
            return Err(CaeError::Validation(
                "safety_factor must be positive".to_owned(),
            ));
        }
        if let Some(limit) = self.deflection_limit_mm
            && (!limit.is_finite() || limit <= 0.0)
        {
            return Err(CaeError::Validation(
                "deflection_limit_mm must be positive".to_owned(),
            ));
        }
        Ok(())
    }
}

fn validate_frame_for_analysis(frame: &Frame, load_case: &str) -> Result<(), CaeError> {
    frame.validate()?;
    if frame.members.len() > MAX_MEMBERS {
        return Err(CaeError::Validation(format!(
            "frame has {} members, limit is {MAX_MEMBERS}",
            frame.members.len()
        )));
    }
    if frame
        .members
        .iter()
        .any(|m| m.id.as_str() == RESERVED_MEMBER)
    {
        return Err(CaeError::Validation(format!(
            "member id {RESERVED_MEMBER:?} is reserved for the maximum"
        )));
    }
    let used: BTreeSet<&Id> = frame.members.iter().flat_map(|m| [&m.n1, &m.n2]).collect();
    let unused: Vec<&str> = frame
        .nodes
        .iter()
        .filter(|n| !used.contains(&n.id))
        .map(|n| n.id.as_str())
        .collect();
    if !unused.is_empty() {
        return Err(CaeError::Validation(format!(
            "nodes on no member: {}",
            unused.join(", ")
        )));
    }
    let supports = frame.supports.as_deref().unwrap_or(&[]);
    let mut restrained: BTreeMap<&Id, BTreeSet<Dof>> = BTreeMap::new();
    let mut total_held = 0usize;
    for support in supports {
        let entry = restrained.entry(&support.node).or_default();
        for &dof in &support.dofs {
            if entry.insert(dof) {
                total_held += 1;
            }
        }
    }
    if total_held < 6 {
        return Err(CaeError::Validation(
            "supports restrain fewer than 6 degrees of freedom: a rigid-body motion is free"
                .to_owned(),
        ));
    }
    let cases = frame
        .load_cases
        .as_deref()
        .ok_or_else(|| CaeError::UnknownCase(load_case.to_owned()))?;
    let selected = cases
        .iter()
        .find(|c| c.id.as_str() == load_case)
        .ok_or_else(|| CaeError::UnknownCase(load_case.to_owned()))?;
    for load in &selected.loads {
        if let Some(held) = restrained.get(&load.node) {
            for (dof, value) in Dof::ALL.into_iter().zip(load.components()) {
                if value.abs() > 0.0 && held.contains(&dof) {
                    return Err(CaeError::Validation(format!(
                        "load case {load_case}: node {} loads restrained {}; move the load to a free node",
                        load.node,
                        dof.as_str()
                    )));
                }
            }
        }
    }
    Ok(())
}

pub fn solve(frame: &Frame, load_case: &str, options: &Options) -> Result<FrameSolution, CaeError> {
    options.validate()?;
    validate_frame_for_analysis(frame, load_case)?;
    solve_frame_refined(frame, load_case, options.elements_per_member)
}

#[must_use]
pub fn judge(frame: &Frame, solution: &FrameSolution, options: &Options, path: &str) -> Answer {
    let case = &solution.load_case;
    let mut answer = Answer::default();
    for (check, value, limit, say) in [
        (
            "equilibrium",
            solution.equilibrium_error,
            options.equilibrium_tol,
            "support forces balance the loads",
        ),
        (
            "mesh_deflection",
            solution.refine_delta_change,
            options.refine_tol_deflection,
            "a finer mesh gives the same deflection",
        ),
        (
            "mesh_stress",
            solution.refine_sigma_change,
            options.refine_tol_stress,
            "a finer mesh gives the same stress",
        ),
    ] {
        answer
            .findings
            .push(Finding::most(path, check, value, limit, "").say(format!("{case}: {say}")));
    }
    if let Some(limit) = options.deflection_limit_mm {
        let deflection = Finding::most(path, "deflection", solution.delta_max_m * 1e3, limit, "mm");
        answer.findings.push(deflection.say(format!(
            "{case}: member {} bends the most",
            solution.delta_max_member
        )));
    } else {
        answer
            .skipped
            .push(format!("{path} gives no deflection_limit"));
    }
    let Some(factor) = options.safety_factor else {
        answer.skipped.push(format!(
            "{path} gives no safety_factor, so stress is not judged"
        ));
        return answer;
    };
    if solution
        .members
        .iter()
        .any(|member| member.stress.iter().any(|at| at.torsion_pa > 0.0))
    {
        answer.skipped.push(format!(
            "{path} carries torque; its stress is judged, its angle of twist is not"
        ));
    }
    for member in &solution.members {
        let strength = frame
            .members
            .iter()
            .find(|known| known.id.as_str() == member.member)
            .and_then(|known| frame.material(&known.material))
            .and_then(|material| material.yield_pa);
        let Some(strength) = strength else {
            answer.skipped.push(format!(
                "{path} member {} has no yield strength",
                member.member
            ));
            continue;
        };
        let check = format!("strength_{}", member.member);
        let limit = strength / factor * 1e-6;
        answer.findings.push(
            Finding::most(path, &check, member.sigma_max_pa * 1e-6, limit, "MPa").say(format!(
                "{case}: stress in member {} against yield / {factor}",
                member.member
            )),
        );
    }
    answer
}
