use arc_syntax::{MachineFix, unit};
use serde::{Deserialize, Serialize};

use super::{ContractFinding, ContractKind, ContractSeverity, terms};
use crate::model::{Design, Node};
use crate::value::Value;

const AXIAL_GAP_TOL_MM: f64 = 0.1;
const MIN_OPENING_CLEAR_MM: f64 = 0.5;
const MIN_SPLIT_PINS: usize = 2;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AxialStopGap {
    pub node: String,
    pub seat_name: String,
    pub seat_len_mm: f64,
    pub stack_len_mm: f64,
    pub gap_mm: f64,
    pub target_node: Option<String>,
    pub file: String,
    pub line: usize,
}

pub(crate) fn length_mm(value: &Value) -> Option<f64> {
    let qty = value.number()?;
    let ok = unit("mm").is_some_and(|u| qty.dims == u.dims) || qty.dims == [0; 5];
    (ok && qty.base.is_finite()).then_some(qty.base)
}

pub(crate) fn find_length<'a, S: AsRef<str>>(
    node: &'a Node,
    names: &'a [S],
) -> Option<(&'a str, f64, String, usize)> {
    for name in names {
        let name = name.as_ref();
        if let Some(fact) = node.facts.iter().find(|fact| fact.name == name)
            && let Some(val) = length_mm(&fact.value)
        {
            return Some((name, val, fact.file.clone(), fact.line));
        }
    }
    None
}

fn line_byte_span(text: &str, target_line: usize) -> (usize, usize) {
    if target_line == 0 {
        return (0, 0);
    }
    let mut offset = 0_usize;
    for (idx, line) in text.split_inclusive('\n').enumerate() {
        if idx + 1 == target_line {
            let trimmed = line.trim_end_matches(['\r', '\n']);
            return (offset, offset + trimmed.len());
        }
        offset += line.len();
    }
    (0, 0)
}

#[must_use]
pub fn axial_stop_gap_to_machine_fix(gap: &AxialStopGap, source: Option<&str>) -> MachineFix {
    let (title, replacement) = if let Some(target) = &gap.target_node {
        let delta = gap.gap_mm;
        (
            format!("adjust spacer `{target}` length by {delta:+.2} mm"),
            format!("length = {:.2} mm", (gap.stack_len_mm + delta).max(0.0)),
        )
    } else {
        (
            format!(
                "shift axial stop on `{}` by {:+.2} mm",
                gap.node, -gap.gap_mm
            ),
            format!("at = {:.2} mm", gap.stack_len_mm),
        )
    };
    let (start, end) = source.map_or((0, 0), |text| line_byte_span(text, gap.line));
    MachineFix {
        title,
        file: gap.file.clone(),
        start,
        end,
        replacement,
    }
}

fn find_spacer_child(node: &Node) -> Option<&Node> {
    node.nodes.iter().find(|child| {
        let n = child.name.to_ascii_lowercase();
        let o = child.of.to_ascii_lowercase();
        ["spacer", "sleeve", "collar"]
            .iter()
            .any(|w| n.contains(w) || o.contains(w))
    })
}

fn collect_axial_gaps(node: &Node, out: &mut Vec<AxialStopGap>) {
    let t = terms();
    let seat = find_length(node, &t.seat_keys);
    let stack = find_length(node, &t.stack_keys);
    if let (Some((seat_name, seat_mm, file, line)), Some((_, stack_mm, _, _))) = (seat, stack) {
        let gap_mm = seat_mm - stack_mm;
        if gap_mm.abs() > AXIAL_GAP_TOL_MM && seat_mm > 0.0 && stack_mm > 0.0 {
            out.push(AxialStopGap {
                node: node.path.clone(),
                seat_name: seat_name.to_owned(),
                seat_len_mm: seat_mm,
                stack_len_mm: stack_mm,
                gap_mm,
                target_node: find_spacer_child(node).map(|c| c.path.clone()),
                file,
                line,
            });
        }
    }
    if let Some(gap_val) = node.hint("cad", "axial_gap").and_then(length_mm)
        && gap_val.abs() > AXIAL_GAP_TOL_MM
    {
        let fact = node.facts.iter().find(|f| f.name == "cad");
        out.push(AxialStopGap {
            node: node.path.clone(),
            seat_name: "cad.axial_gap".to_owned(),
            seat_len_mm: gap_val,
            stack_len_mm: 0.0,
            gap_mm: gap_val,
            target_node: find_spacer_child(node).map(|c| c.path.clone()),
            file: fact.map_or_else(String::new, |f| f.file.clone()),
            line: fact.map_or(0, |f| f.line),
        });
    }
    for child in &node.nodes {
        collect_axial_gaps(child, out);
    }
}

#[must_use]
pub fn check_axial_stop_gaps_with_sources(
    design: &Design,
    sources: &[(String, String)],
) -> Vec<ContractFinding> {
    let mut gaps = Vec::new();
    collect_axial_gaps(&design.root, &mut gaps);
    gaps.into_iter()
        .map(|gap| {
            let source = sources
                .iter()
                .find(|(path, _)| path == &gap.file)
                .map(|(_, text)| text.as_str());
            let mfix = axial_stop_gap_to_machine_fix(&gap, source);
            let kind_word = if gap.gap_mm > 0.0 {
                "clearance gap"
            } else {
                "interference"
            };
            ContractFinding {
                kind: ContractKind::AxialStopGap,
                severity: ContractSeverity::Error,
                part: gap.node.clone(),
                message: format!(
                    "axial stop {kind_word} of {:+.2} mm on `{}` ({} {:.2} mm vs stack {:.2} mm)",
                    gap.gap_mm, gap.node, gap.seat_name, gap.seat_len_mm, gap.stack_len_mm
                ),
                fix: mfix.title.clone(),
                machine_fix: Some(mfix),
            }
        })
        .collect()
}

#[must_use]
pub fn check_axial_stop_gaps(design: &Design) -> Vec<ContractFinding> {
    check_axial_stop_gaps_with_sources(design, &[])
}

#[must_use]
pub fn check_hub_clamp(design: &Design) -> Vec<ContractFinding> {
    let mut out = Vec::new();
    for node in design.root.walk() {
        let hub = find_length(node, &["hub_len", "hub_length", "boss_len", "boss_length"]);
        let seat = find_length(
            node,
            &[
                "seat_len",
                "seat_length",
                "journal_len",
                "journal_length",
                "step_len",
                "step_length",
            ],
        );
        if let (Some((hub_name, hub_mm, _, _)), Some((seat_name, seat_mm, _, _))) = (hub, seat)
            && hub_mm > 0.0
            && seat_mm > 0.0
            && hub_mm <= seat_mm
        {
            out.push(ContractFinding {
                kind: ContractKind::HubClamp,
                severity: ContractSeverity::Error,
                part: node.path.clone(),
                message: format!(
                    "hub clamp violation on `{}`: {hub_name} ({hub_mm:.2} mm) <= {seat_name} ({seat_mm:.2} mm)",
                    node.path
                ),
                fix: format!(
                    "ensure `{hub_name}` > `{seat_name}` so clamp presses hub face, not seat shoulder"
                ),
                machine_fix: None,
            });
        }
    }
    out
}

fn node_is_split(node: &Node) -> bool {
    let hint_split = node.hint("cad", "split").is_some_and(|val| match val {
        Value::Flag(flag) => *flag,
        Value::Record(_) | Value::List(_) | Value::Text(_) => true,
        _ => false,
    });
    hint_split || node.fact("split").and_then(Value::flag) == Some(true)
}

#[must_use]
pub fn check_disassembly_openings(design: &Design) -> Vec<ContractFinding> {
    let mut out = Vec::new();
    for node in design.root.walk() {
        if node.of == "way_in" {
            let widest = node.fact("widest").and_then(length_mm).unwrap_or(0.0);
            let bore = node.fact("bore").and_then(length_mm).unwrap_or(0.0);
            let sleeve = node.fact("sleeve").and_then(length_mm).unwrap_or(0.0);
            let clear = node.fact("clear").and_then(length_mm).unwrap_or(1.0);
            let split = node.fact("split").and_then(Value::flag).unwrap_or(false);
            let opening = bore.max(sleeve);
            if !split && widest > 0.0 && opening > 0.0 && widest + clear > opening {
                out.push(ContractFinding {
                    kind: ContractKind::DisassemblyOpening,
                    severity: ContractSeverity::Error,
                    part: node.path.clone(),
                    message: format!(
                        "disassembly blocked at `{}`: widest {widest:.2} + clear {clear:.2} > opening {opening:.2} mm",
                        node.path
                    ),
                    fix: "enlarge enclosure opening bore/sleeve or split enclosure along this axis"
                        .to_owned(),
                    machine_fix: None,
                });
            }
            continue;
        }
        let n = node.name.to_ascii_lowercase();
        let o = node.of.to_ascii_lowercase();
        let is_enclosure = terms()
            .enclosure_words
            .iter()
            .any(|w| n.contains(w.as_str()) || o.contains(w.as_str()));
        if !is_enclosure || node_is_split(node) {
            continue;
        }
        let Some((_, opening_d, _, _)) =
            find_length(node, &["opening_d", "bore_d", "mouth_d", "opening"])
        else {
            continue;
        };
        for child in &node.nodes {
            let is_rotating = child.hint("cad", "rolling").is_some()
                || child.hint("cad", "teeth").is_some()
                || child.fact("teeth").is_some();
            if !is_rotating {
                continue;
            }
            if let Some((dim_name, part_d, _, _)) =
                find_length(child, &["tip_d", "outer_d", "od", "wheel_d"])
                && part_d + MIN_OPENING_CLEAR_MM > opening_d
            {
                out.push(ContractFinding {
                    kind: ContractKind::DisassemblyOpening,
                    severity: ContractSeverity::Error,
                    part: child.path.clone(),
                    message: format!(
                        "internal `{}` ({dim_name}={part_d:.2} mm) cannot pass opening `{}` ({opening_d:.2} mm)",
                        child.path, node.path
                    ),
                    fix: "split enclosure or enlarge access opening above largest rotating diameter"
                        .to_owned(),
                    machine_fix: None,
                });
            }
        }
    }
    out
}

pub(crate) fn is_locating_pin(node: &Node) -> bool {
    let has_word = |s: &str| {
        let low = s.to_ascii_lowercase();
        !low.contains("pinion")
            && !low.contains("spindle")
            && (low.contains("dowel")
                || low.contains("taper_pin")
                || low.contains("locating_pin")
                || low == "pin"
                || low.ends_with("_pin")
                || low.starts_with("pin_"))
    };
    has_word(&node.name) || has_word(&node.of) || node.role.as_deref().is_some_and(has_word)
}

#[must_use]
pub fn check_split_line(design: &Design) -> Vec<ContractFinding> {
    let mut out = Vec::new();
    for node in design.root.walk() {
        let t = terms();
        let has_split = node_is_split(node) || t.split_keys.iter().any(|k| node.fact(k).is_some());
        if !has_split {
            continue;
        }
        let explicit_pins = node
            .fact("dowel_count")
            .or_else(|| node.fact("pin_count"))
            .or_else(|| node.fact("locating_pins"))
            .and_then(Value::number)
            .and_then(|q| {
                (q.base.is_finite() && q.base >= 0.0)
                    .then(|| format!("{:.0}", q.base.floor()).parse::<usize>().ok())
                    .flatten()
            });
        let child_pins: usize = node
            .walk()
            .skip(1)
            .filter(|child| !child.cut && is_locating_pin(child))
            .map(|child| child.poses.len().max(1))
            .sum();
        let pin_count = explicit_pins.unwrap_or(child_pins);
        if pin_count < MIN_SPLIT_PINS {
            out.push(ContractFinding {
                kind: ContractKind::SplitLine,
                severity: ContractSeverity::Error,
                part: node.path.clone(),
                message: format!(
                    "split enclosure `{}` has {pin_count} locating pin(s); requires >= {MIN_SPLIT_PINS}",
                    node.path
                ),
                fix: format!("add >= {MIN_SPLIT_PINS} dowel or taper pins on `{}`", node.path),
                machine_fix: None,
            });
        }
        let split_z = find_length(node, &["split_z", "parting_z"]).map(|(_, v, _, _)| v);
        let cover_z = find_length(node, &t.cover_fastener_z_keys).map(|(_, v, _, _)| v);
        let fastener_d =
            find_length(node, &t.fastener_d_keys).map_or(8.0, |(_, v, _, _)| v.max(1.0));
        if let (Some(sz), Some(cz)) = (split_z, cover_z)
            && (cz - sz).abs() < fastener_d
        {
            out.push(ContractFinding {
                kind: ContractKind::SplitLine,
                severity: ContractSeverity::Error,
                part: node.path.clone(),
                message: format!(
                    "cover/bore fastener plane (z={cz:.2} mm) collides with split rim plane (z={sz:.2} mm)"
                ),
                fix: "offset cover/bore fasteners from split rim plane by >= 1 fastener diameter"
                    .to_owned(),
                machine_fix: None,
            });
        }
    }
    out
}
