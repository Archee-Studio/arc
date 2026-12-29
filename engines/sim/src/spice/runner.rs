use std::collections::BTreeMap;
use std::io::{ErrorKind, Write};
use std::process::{Command, Stdio};

use crate::error::SimError;
use crate::spice::{
    SpiceMnaSnapshot, SpiceSimReport, SpiceSimSpec, build_ngspice_deck, normalize_node,
};

pub fn evaluate_spice_report(spec: &SpiceSimSpec, report: &mut SpiceSimReport) {
    let mut violations = Vec::new();
    if !report.converged {
        violations.push("spice analysis did not converge".to_owned());
    }
    if !report.max_kcl_residual_a.is_finite() {
        violations.push("max_kcl_residual_a is non-finite".to_owned());
    } else if report.max_kcl_residual_a > spec.max_kcl_residual_a {
        violations.push(format!(
            "max KCL residual {:.3e} A exceeds limit {:.3e} A",
            report.max_kcl_residual_a, spec.max_kcl_residual_a
        ));
    }
    for (node, &v) in &report.node_voltages {
        if !v.is_finite() {
            violations.push(format!("node '{node}' voltage is non-finite"));
        } else if v.abs() > spec.max_node_voltage_v {
            violations.push(format!(
                "node '{node}' voltage {v:.4} V exceeds limit {:.4} V",
                spec.max_node_voltage_v
            ));
        }
    }
    for (src, &i) in &report.source_currents {
        if !i.is_finite() {
            violations.push(format!("source '{src}' current is non-finite"));
        }
    }
    for (comp, &p) in &report.component_powers_w {
        if !p.is_finite() {
            violations.push(format!("component '{comp}' power is non-finite"));
        } else if let Some(limit) = spec.max_power_w
            && p > limit
        {
            violations.push(format!("component '{comp}' power {p:.4} W exceeds limit {limit:.4} W"));
        }
    }
    for pnode in &spec.probe_nodes {
        let norm = normalize_node(pnode);
        if norm != "0" && !report.node_voltages.contains_key(&norm) {
            violations.push(format!("missing reported voltage for probe node '{pnode}'"));
        }
    }
    report.passed = violations.is_empty();
    report.violations = violations;
}

#[must_use]
pub fn report_from_mna_snapshot(spec: &SpiceSimSpec, snapshot: SpiceMnaSnapshot) -> SpiceSimReport {
    let mut report = SpiceSimReport {
        analysis_kind: spec.analysis.as_str(),
        converged: true,
        max_kcl_residual_a: snapshot.max_kcl_residual_a,
        node_voltages: snapshot.node_voltages,
        source_currents: snapshot.source_currents,
        component_powers_w: snapshot.resistor_powers,
        waveform: Vec::new(),
        passed: false,
        violations: Vec::new(),
    };
    evaluate_spice_report(spec, &mut report);
    for overload in snapshot.overloads {
        report.violations.push(format!("power overload: {overload}"));
    }
    report.passed = report.violations.is_empty();
    report
}

fn parse_ngspice_stdout(spec: &SpiceSimSpec, stdout: &str) -> SpiceSimReport {
    let mut node_voltages = BTreeMap::new();
    let mut source_currents = BTreeMap::new();
    for line in stdout.lines() {
        let trimmed = line.trim();
        if let Some((lhs, rhs)) = trimmed.split_once('=')
            && let Ok(val) = rhs.trim().parse::<f64>()
            && let Some(prefix) = lhs.trim().get(..2)
            && let Some(rest) = lhs.trim().get(2..)
            && let Some(inner) = rest.strip_suffix(')')
        {
            if prefix.eq_ignore_ascii_case("v(") {
                let _prev = node_voltages.insert(normalize_node(inner), val);
            } else if prefix.eq_ignore_ascii_case("i(") {
                let _prev = source_currents.insert(inner.to_ascii_lowercase(), val);
            }
        }
    }
    let lower = stdout.to_ascii_lowercase();
    let converged = !lower.contains("singular matrix") && !lower.contains("no convergence");
    let mut report = SpiceSimReport {
        analysis_kind: spec.analysis.as_str(),
        converged,
        max_kcl_residual_a: 0.0,
        node_voltages,
        source_currents,
        component_powers_w: BTreeMap::new(),
        waveform: Vec::new(),
        passed: false,
        violations: Vec::new(),
    };
    evaluate_spice_report(spec, &mut report);
    report
}

pub fn run_ngspice(spec: &SpiceSimSpec, ngspice_cmd: &str) -> Result<SpiceSimReport, SimError> {
    let deck = build_ngspice_deck(spec)?;
    if ngspice_cmd.trim().is_empty() || ngspice_cmd.contains('\0') {
        return Err(SimError::InvalidSpec {
            field: "ngspice_cmd",
            detail: "must be a non-empty executable path without NUL bytes".to_owned(),
        });
    }
    let mut child = Command::new(ngspice_cmd)
        .arg("-b")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|err| {
            if err.kind() == ErrorKind::NotFound {
                SimError::BackendUnavailable {
                    backend: "ngspice",
                    hint: format!(
                        "executable '{ngspice_cmd}' not found; install ngspice or use arc-ecad MNA"
                    ),
                }
            } else {
                SimError::SubprocessIo {
                    backend: "ngspice",
                    detail: err.to_string(),
                }
            }
        })?;
    if let Some(mut stdin) = child.stdin.take()
        && let Err(err) = stdin.write_all(deck.as_bytes())
        && err.kind() != ErrorKind::BrokenPipe
    {
        return Err(SimError::SubprocessIo {
            backend: "ngspice",
            detail: err.to_string(),
        });
    }
    let output = child.wait_with_output().map_err(|err| SimError::SubprocessIo {
        backend: "ngspice",
        detail: err.to_string(),
    })?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
        return Err(SimError::SubprocessFailed {
            backend: "ngspice",
            exit_code: output.status.code(),
            stderr,
        });
    }
    let stdout = String::from_utf8(output.stdout).map_err(|err| SimError::InvalidOutput {
        backend: "ngspice",
        detail: format!("non-utf8 stdout: {err}"),
    })?;
    Ok(parse_ngspice_stdout(spec, &stdout))
}

#[cfg(test)]
mod tests {
    use super::parse_ngspice_stdout;
    use crate::spice::{SpiceAnalysis, SpiceComponent, SpiceSimSpec};

    #[test]
    fn parse_ngspice_stdout_accepts_uppercase_and_flags_non_finite() {
        let spec = SpiceSimSpec {
            title: "t".to_owned(),
            analysis: SpiceAnalysis::DcOp,
            components: vec![SpiceComponent::VoltageSource {
                name: "V1".to_owned(),
                node_pos: "vin".to_owned(),
                node_neg: "0".to_owned(),
                volts: 5.0,
            }],
            max_kcl_residual_a: 1e-6,
            max_node_voltage_v: 10.0,
            max_power_w: None,
            probe_nodes: vec!["vin".to_owned()],
        };
        let ok = parse_ngspice_stdout(&spec, "V(VIN) = 5.0\nI(V1) = -0.02\n");
        assert!(ok.passed);
        assert_eq!(ok.node_voltages.get("vin").copied(), Some(5.0));
        assert_eq!(ok.source_currents.get("v1").copied(), Some(-0.02));

        let bad = parse_ngspice_stdout(&spec, "v(vin) = 5.0\nV(glitch) = NaN\n");
        assert!(!bad.passed);
        assert!(bad.violations.iter().any(|v| v.contains("non-finite")));

        let bad_curr = parse_ngspice_stdout(&spec, "v(vin) = 5.0\nI(V1) = inf\n");
        assert!(!bad_curr.passed);
        assert!(bad_curr.violations.iter().any(|v| v.contains("current is non-finite")));
    }
}
