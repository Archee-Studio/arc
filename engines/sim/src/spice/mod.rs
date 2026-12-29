pub(crate) mod runner;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use arc_compiler::air::Digest;

use crate::error::SimError;

pub const SPICE_SPEC_DOMAIN: &[u8] = b"arc.sim.spice.0.1.0\0";

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SpiceAnalysis {
    DcOp,
    AcSweep {
        points_per_decade: u32,
        start_hz: f64,
        stop_hz: f64,
    },
    Transient {
        step_s: f64,
        stop_s: f64,
    },
}

impl SpiceAnalysis {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::DcOp => "op",
            Self::AcSweep { .. } => "ac",
            Self::Transient { .. } => "tran",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum SpiceComponent {
    Resistor {
        name: String,
        node_a: String,
        node_b: String,
        ohms: f64,
        rating_w: Option<f64>,
    },
    Capacitor {
        name: String,
        node_a: String,
        node_b: String,
        farads: f64,
    },
    Inductor {
        name: String,
        node_a: String,
        node_b: String,
        henries: f64,
    },
    VoltageSource {
        name: String,
        node_pos: String,
        node_neg: String,
        volts: f64,
    },
    CurrentSource {
        name: String,
        node_pos: String,
        node_neg: String,
        amps: f64,
    },
    Diode {
        name: String,
        anode: String,
        cathode: String,
        model: String,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct SpiceSimSpec {
    pub title: String,
    pub analysis: SpiceAnalysis,
    pub components: Vec<SpiceComponent>,
    pub max_kcl_residual_a: f64,
    pub max_node_voltage_v: f64,
    pub max_power_w: Option<f64>,
    pub probe_nodes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpicePreflight {
    pub node_count: usize,
    pub component_count: usize,
    pub has_ground: bool,
    pub ground_node: String,
    pub node_names: Vec<String>,
    pub component_names: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SpiceMnaSnapshot {
    pub node_voltages: BTreeMap<String, f64>,
    pub source_currents: BTreeMap<String, f64>,
    pub resistor_powers: BTreeMap<String, f64>,
    pub max_kcl_residual_a: f64,
    pub overloads: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SpiceWaveformPoint {
    pub x: f64,
    pub values: BTreeMap<String, f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SpiceSimReport {
    pub analysis_kind: &'static str,
    pub converged: bool,
    pub max_kcl_residual_a: f64,
    pub node_voltages: BTreeMap<String, f64>,
    pub source_currents: BTreeMap<String, f64>,
    pub component_powers_w: BTreeMap<String, f64>,
    pub waveform: Vec<SpiceWaveformPoint>,
    pub passed: bool,
    pub violations: Vec<String>,
}

fn spice_err(detail: String) -> SimError {
    SimError::SpiceInvalid { detail }
}

pub(crate) fn is_ground(node: &str) -> bool {
    node == "0" || node.eq_ignore_ascii_case("GND")
}

pub(crate) fn normalize_node(node: &str) -> String {
    if is_ground(node) {
        "0".to_owned()
    } else {
        node.trim().to_ascii_lowercase()
    }
}

fn record_comp(comp_names: &mut BTreeSet<String>, name: &str) -> Result<(), SimError> {
    if name.trim().is_empty() || !comp_names.insert(name.to_ascii_uppercase()) {
        return Err(spice_err(format!("duplicate or empty component name '{name}'")));
    }
    Ok(())
}

fn validate_node(raw: &str, comp: &str, nodes: &mut BTreeSet<String>) -> Result<(), SimError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.contains(char::is_whitespace) {
        return Err(spice_err(format!("invalid node '{raw}' in component '{comp}'")));
    }
    let _inserted = nodes.insert(normalize_node(trimmed));
    Ok(())
}

fn check_pos_finite(v: f64, label: &str, comp: &str) -> Result<(), SimError> {
    if !v.is_finite() || v <= 0.0 {
        return Err(spice_err(format!("{label} in component '{comp}' must be finite and > 0")));
    }
    Ok(())
}

pub fn preflight_spice_spec(spec: &SpiceSimSpec) -> Result<SpicePreflight, SimError> {
    if spec.components.is_empty() {
        return Err(spice_err("circuit has no components".to_owned()));
    }
    if !spec.max_kcl_residual_a.is_finite() || spec.max_kcl_residual_a < 0.0 {
        return Err(SimError::InvalidSpec {
            field: "max_kcl_residual_a",
            detail: "must be finite and >= 0".to_owned(),
        });
    }
    if !spec.max_node_voltage_v.is_finite() || spec.max_node_voltage_v <= 0.0 {
        return Err(SimError::InvalidSpec {
            field: "max_node_voltage_v",
            detail: "must be finite and > 0".to_owned(),
        });
    }
    if let Some(p) = spec.max_power_w
        && (!p.is_finite() || p <= 0.0)
    {
        return Err(SimError::InvalidSpec {
            field: "max_power_w",
            detail: "must be finite and > 0".to_owned(),
        });
    }

    match spec.analysis {
        SpiceAnalysis::DcOp => {}
        SpiceAnalysis::AcSweep { points_per_decade, start_hz, stop_hz } => {
            if points_per_decade == 0 {
                return Err(spice_err("ac sweep points_per_decade must be > 0".to_owned()));
            }
            if !start_hz.is_finite()
                || !stop_hz.is_finite()
                || start_hz <= 0.0
                || stop_hz <= start_hz
            {
                return Err(spice_err("ac sweep requires 0 < start_hz < stop_hz".to_owned()));
            }
        }
        SpiceAnalysis::Transient { step_s, stop_s } => {
            if !step_s.is_finite() || !stop_s.is_finite() || step_s <= 0.0 || stop_s < step_s {
                return Err(spice_err("transient analysis requires 0 < step_s <= stop_s".to_owned()));
            }
        }
    }

    let mut comp_names = BTreeSet::new();
    let mut nodes = BTreeSet::new();
    for comp in &spec.components {
        match comp {
            SpiceComponent::Resistor { name, node_a, node_b, ohms, rating_w } => {
                record_comp(&mut comp_names, name)?;
                check_pos_finite(*ohms, "resistance", name)?;
                if let Some(rw) = rating_w {
                    check_pos_finite(*rw, "power rating", name)?;
                }
                validate_node(node_a, name, &mut nodes)?;
                validate_node(node_b, name, &mut nodes)?;
            }
            SpiceComponent::Capacitor { name, node_a, node_b, farads } => {
                record_comp(&mut comp_names, name)?;
                check_pos_finite(*farads, "capacitance", name)?;
                validate_node(node_a, name, &mut nodes)?;
                validate_node(node_b, name, &mut nodes)?;
            }
            SpiceComponent::Inductor { name, node_a, node_b, henries } => {
                record_comp(&mut comp_names, name)?;
                check_pos_finite(*henries, "inductance", name)?;
                validate_node(node_a, name, &mut nodes)?;
                validate_node(node_b, name, &mut nodes)?;
            }
            SpiceComponent::VoltageSource { name, node_pos, node_neg, volts } => {
                record_comp(&mut comp_names, name)?;
                if !volts.is_finite() {
                    return Err(SimError::NonFinite { field: "volts", value: *volts });
                }
                validate_node(node_pos, name, &mut nodes)?;
                validate_node(node_neg, name, &mut nodes)?;
            }
            SpiceComponent::CurrentSource { name, node_pos, node_neg, amps } => {
                record_comp(&mut comp_names, name)?;
                if !amps.is_finite() {
                    return Err(SimError::NonFinite { field: "amps", value: *amps });
                }
                validate_node(node_pos, name, &mut nodes)?;
                validate_node(node_neg, name, &mut nodes)?;
            }
            SpiceComponent::Diode { name, anode, cathode, model } => {
                record_comp(&mut comp_names, name)?;
                if model.trim().is_empty() {
                    return Err(spice_err(format!("diode '{name}' has empty model")));
                }
                validate_node(anode, name, &mut nodes)?;
                validate_node(cathode, name, &mut nodes)?;
            }
        }
    }

    let has_ground = nodes.contains("0");
    if !has_ground {
        return Err(spice_err("circuit missing reference ground node '0' or 'GND'".to_owned()));
    }
    for pnode in &spec.probe_nodes {
        let norm = normalize_node(pnode);
        if !nodes.contains(&norm) {
            return Err(spice_err(format!("probe node '{pnode}' does not exist in circuit")));
        }
    }

    Ok(SpicePreflight {
        node_count: nodes.len(),
        component_count: spec.components.len(),
        has_ground,
        ground_node: "0".to_owned(),
        node_names: nodes.into_iter().collect(),
        component_names: comp_names.into_iter().collect(),
    })
}

pub fn build_ngspice_deck(spec: &SpiceSimSpec) -> Result<String, SimError> {
    let _preflight = preflight_spice_spec(spec)?;
    let title = spec.title.replace(['\r', '\n'], " ");
    let mut out = String::new();
    let _w = writeln!(&mut out, "{title}");
    for comp in &spec.components {
        match comp {
            SpiceComponent::Resistor { name, node_a, node_b, ohms, .. } => {
                let _w = writeln!(
                    &mut out,
                    "{name} {} {} {ohms:.12e}",
                    normalize_node(node_a),
                    normalize_node(node_b)
                );
            }
            SpiceComponent::Capacitor { name, node_a, node_b, farads } => {
                let _w = writeln!(
                    &mut out,
                    "{name} {} {} {farads:.12e}",
                    normalize_node(node_a),
                    normalize_node(node_b)
                );
            }
            SpiceComponent::Inductor { name, node_a, node_b, henries } => {
                let _w = writeln!(
                    &mut out,
                    "{name} {} {} {henries:.12e}",
                    normalize_node(node_a),
                    normalize_node(node_b)
                );
            }
            SpiceComponent::VoltageSource { name, node_pos, node_neg, volts } => {
                let _w = writeln!(
                    &mut out,
                    "{name} {} {} DC {volts:.12e}",
                    normalize_node(node_pos),
                    normalize_node(node_neg)
                );
            }
            SpiceComponent::CurrentSource { name, node_pos, node_neg, amps } => {
                let _w = writeln!(
                    &mut out,
                    "{name} {} {} DC {amps:.12e}",
                    normalize_node(node_pos),
                    normalize_node(node_neg)
                );
            }
            SpiceComponent::Diode { name, anode, cathode, model } => {
                let _w = writeln!(
                    &mut out,
                    "{name} {} {} {model}",
                    normalize_node(anode),
                    normalize_node(cathode)
                );
            }
        }
    }
    match spec.analysis {
        SpiceAnalysis::DcOp => {
            let _w = writeln!(&mut out, ".op");
        }
        SpiceAnalysis::AcSweep { points_per_decade, start_hz, stop_hz } => {
            let _w = writeln!(
                &mut out,
                ".ac dec {points_per_decade} {start_hz:.12e} {stop_hz:.12e}"
            );
        }
        SpiceAnalysis::Transient { step_s, stop_s } => {
            let _w = writeln!(&mut out, ".tran {step_s:.12e} {stop_s:.12e}");
        }
    }
    if !spec.probe_nodes.is_empty() {
        let exprs = spec
            .probe_nodes
            .iter()
            .map(|n| format!("v({})", normalize_node(n)))
            .collect::<Vec<_>>()
            .join(" ");
        let _w = writeln!(&mut out, ".print {} {exprs}", spec.analysis.as_str());
    }
    let _w = writeln!(&mut out, ".end");
    Ok(out)
}

#[must_use]
pub fn digest_spice_spec(spec: &SpiceSimSpec) -> Digest {
    let mut h = blake3::Hasher::new();
    let _u0 = h.update(SPICE_SPEC_DOMAIN);
    let _u1 = h.update(spec.title.as_bytes());
    let _u2 = h.update(spec.analysis.as_str().as_bytes());
    if let Ok(deck) = build_ngspice_deck(spec) {
        let _u3 = h.update(deck.as_bytes());
    }
    Digest(*h.finalize().as_bytes())
}
