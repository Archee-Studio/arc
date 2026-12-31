use std::fmt::Write as _;

use arc_machine::{Machine, Motion};
use arc_sim::kinematics::{LoopReport, MechanismReport, analyze_machine};

use super::Tally;

const SWEEP_STEPS: usize = 72;

pub(crate) fn analyze(machine: &Machine) -> Option<LoopReport> {
    machine.motion.pairs.is_empty().then(|| analyze_machine(machine, SWEEP_STEPS))
}

pub(crate) fn failed(report: Option<&LoopReport>) -> bool {
    report.is_some_and(|r| !r.mechanisms.is_empty() && !r.passed)
}

pub(crate) fn judge(motion: Option<&Motion>, kin: Option<&LoopReport>, no_motion: &str, no_bodies: &dyn Fn() -> Tally) -> Tally {
    match motion {
        None => no_bodies(),
        Some(m) if !m.faults.is_empty() => Tally::Failed(m.faults.join("; ")),
        Some(m) if m.pairs.is_empty() => match kin {
            Some(r) if !r.mechanisms.is_empty() => {
                if r.passed { Tally::Passed } else { Tally::Failed(r.issues.join("; ")) }
            }
            _ => Tally::NotRun(no_motion.to_owned()),
        },
        Some(m) if m.swept_checks > 0 => Tally::Passed,
        Some(_) => Tally::NotRun("no swept gear checks ran".to_owned()),
    }
}

fn kind_label(m: &MechanismReport) -> &'static str {
    let n = m.name.to_ascii_lowercase();
    if n.contains("crank_slider") { "crank-slider" }
    else if n.contains("scotch_yoke") { "scotch-yoke" }
    else if n.contains("four_bar") || n.contains("4bar") { "four-bar" }
    else if n.contains("radial") { "radial-hub" }
    else if n.contains("belt") { "v-belt" }
    else if n.contains("stephenson") { "stephenson-link" }
    else { "mechanism" }
}

pub(crate) fn render_human(report: &LoopReport, out: &mut String) {
    let _w = writeln!(
        out,
        "  motion: {} mechanism loop(s), swept_steps={}, clash_count={}, clearance_margin={:.3} mm, pass={}",
        report.mechanisms.len(),
        report.swept_steps,
        report.clash_count,
        report.clearance_margin_m * 1000.0,
        report.passed
    );
    for m in &report.mechanisms {
        let mut line = format!(
            "    {} ({}): {}/{} converged, dof={}, stroke={:.2} mm, trans=[{:.1}, {:.1}] deg",
            kind_label(m),
            m.name,
            m.steps_converged,
            m.steps_total,
            m.mechanism_dof,
            m.stroke_mm,
            m.min_transmission_deg,
            m.max_transmission_deg
        );
        if let Some(c) = m.slot_clearance_mm {
            let _w = write!(&mut line, ", slot_clr={c:.3} mm");
        }
        if let Some(b) = &m.belt {
            let _w = write!(&mut line, ", wrap={:.1} deg, ratio={:.2}", b.wrap_small_deg, b.tension_ratio);
        }
        let _w = writeln!(out, "{line}, pass={}", m.passed);
        for iss in &m.issues {
            let _w = writeln!(out, "      KIN_ISSUE: {iss}");
        }
    }
}

pub(crate) fn render_json(
    report: &LoopReport,
    esc: &dyn Fn(&str) -> String,
    fnum: &dyn Fn(f64) -> String,
) -> String {
    let loops = report
        .mechanisms
        .iter()
        .map(|m| {
            let issues = m.issues.iter().map(|i| esc(i)).collect::<Vec<_>>().join(",");
            format!(
                "{{\"kind\":{},\"name\":{},\"passed\":{},\"steps_converged\":{},\"steps_total\":{},\"dof\":{},\"stroke_mm\":{},\"min_transmission_deg\":{},\"max_transmission_deg\":{},\"max_obliquity_deg\":{},\"issues\":[{issues}]}}",
                esc(kind_label(m)),
                esc(&m.name),
                m.passed,
                m.steps_converged,
                m.steps_total,
                m.mechanism_dof,
                fnum(m.stroke_mm),
                fnum(m.min_transmission_deg),
                fnum(m.max_transmission_deg),
                fnum(m.max_obliquity_deg)
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    let issues = report.issues.iter().map(|i| esc(i)).collect::<Vec<_>>().join(",");
    format!(
        "{{\"mode\":\"kinematics\",\"passed\":{},\"swept_steps\":{},\"clash_count\":{},\"clearance_margin_mm\":{},\"mechanisms\":[{loops}],\"issues\":[{issues}]}}",
        report.passed,
        report.swept_steps,
        report.clash_count,
        fnum(report.clearance_margin_m * 1000.0)
    )
}
