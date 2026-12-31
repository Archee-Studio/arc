use std::collections::BTreeSet;

use arc_kernel::mesh::{AssemblyBody, MotionClashFinding, MotionStep, check_motion_clashes};
use arc_machine::Machine;

use crate::kinematics::{LoopReport, infer_from_machine, solve_all};

#[must_use]
pub fn skin_model_margin_m(c_max_mm: f64, seat_len_mm: f64, arm_len_mm: f64, perp_tol_mm: f64) -> f64 {
    let tilt_mm = if seat_len_mm > 1e-6 && c_max_mm > 0.0 && arm_len_mm > 0.0 {
        let psi = (2.0 * c_max_mm / seat_len_mm).atan();
        arm_len_mm * psi.sin()
    } else {
        0.0
    };
    let rss_mm = tilt_mm.hypot(perp_tol_mm.max(0.0));
    rss_mm * 1e-3
}

pub fn swept_clash_check(
    bodies: &[AssemblyBody],
    steps: &[MotionStep],
    clearance_tol_m: f64,
    skip_pairs: &[(String, String)],
) -> Result<Vec<MotionClashFinding>, String> {
    let raw = check_motion_clashes(bodies, steps, clearance_tol_m).map_err(|e| e.to_string())?;
    let mut skip: BTreeSet<(&str, &str)> = BTreeSet::new();
    for (a, b) in skip_pairs {
        let (x, y) = if a <= b { (a.as_str(), b.as_str()) } else { (b.as_str(), a.as_str()) };
        let _ = skip.insert((x, y));
    }
    Ok(raw
        .into_iter()
        .filter(|mc| {
            let (a, b) = (mc.finding.body_a.as_str(), mc.finding.body_b.as_str());
            let key = if a <= b { (a, b) } else { (b, a) };
            !skip.contains(&key)
        })
        .collect())
}

#[must_use]
pub fn analyze_machine(machine: &Machine, n_steps: usize) -> LoopReport {
    let specs = infer_from_machine(machine);
    let mechanisms = solve_all(&specs, n_steps);
    let mut issues = Vec::new();
    let mut all_ok = true;
    for m in &mechanisms {
        if !m.passed {
            all_ok = false;
            for iss in &m.issues {
                issues.push(format!("{}: {iss}", m.name));
            }
        }
    }
    let swept_steps = mechanisms.iter().map(|m| m.steps_converged).max().unwrap_or(0);
    LoopReport {
        mechanisms,
        swept_steps,
        clash_count: 0,
        clearance_margin_m: skin_model_margin_m(0.025, 16.0, 60.0, 0.01),
        passed: all_ok,
        issues,
    }
}
