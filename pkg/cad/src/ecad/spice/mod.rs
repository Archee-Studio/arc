pub(crate) mod eng_value;
pub(crate) mod ir;
pub(crate) mod mna;

use std::collections::BTreeMap;
use std::fmt::Write as _;

use arc_sys::fs::Fs;

use crate::ecad::spice::eng_value::{format_eng_value, parse_eng_value};
use crate::ecad::error::EcadError;
use crate::ecad::spice::ir::{Circuit, Component, ComponentKind, ECAD_SCHEMA_VERSION};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkippedCard {
    pub line: usize,
    pub card: String,
    pub reason: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LiftReport {
    pub title: String,
    pub lifted_count: usize,
    pub comment_count: usize,
    pub control_cards: Vec<String>,
    pub skipped: Vec<SkippedCard>,
    pub node_count: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpiceSummary {
    pub title: String,
    pub line_count: usize,
    pub component_count: usize,
    pub comment_count: usize,
    pub has_op: bool,
    pub has_end: bool,
    pub unrecognized_count: usize,
}

pub fn emit_spice(circuit: &Circuit) -> Result<String, EcadError> {
    circuit.validate()?;
    let mut out = String::new();
    let _w1 = writeln!(out, "* {}", circuit.title);
    let _w2 = writeln!(out, "* arc-ecad {ECAD_SCHEMA_VERSION}");
    for comp in &circuit.components {
        if let Some(rating) = comp.power_rating_w {
            let _wr = writeln!(out, "* @prating {} {}", comp.name, format_eng_value(rating));
        }
        match comp.kind {
            ComponentKind::Resistor
            | ComponentKind::Capacitor
            | ComponentKind::Inductor => {
                let _w = writeln!(
                    out,
                    "{} {} {} {}",
                    comp.name,
                    comp.node_pos,
                    comp.node_neg,
                    format_eng_value(comp.value)
                );
            }
            ComponentKind::VoltageSource | ComponentKind::CurrentSource => {
                let _w = writeln!(
                    out,
                    "{} {} {} DC {}",
                    comp.name,
                    comp.node_pos,
                    comp.node_neg,
                    format_eng_value(comp.value)
                );
            }
            ComponentKind::Diode => {
                let model = comp.model.as_deref().unwrap_or("D_GENERIC");
                let _w = writeln!(out, "{} {} {} {}", comp.name, comp.node_pos, comp.node_neg, model);
                let _wf = writeln!(out, "* @vf {} {}", comp.name, format_eng_value(comp.value));
            }
        }
    }
    let _wop = writeln!(out, ".op");
    let _wend = writeln!(out, ".end");
    Ok(out)
}

fn join_continuations(text: &str) -> Vec<(usize, String)> {
    let mut logical: Vec<(usize, String)> = Vec::new();
    for (idx, raw_line) in text.lines().enumerate() {
        let line_no = idx.saturating_add(1);
        let trimmed = raw_line.trim();
        if let Some(rest) = trimmed.strip_prefix('+')
            && let Some(prev) = logical.last_mut()
        {
            prev.1.push(' ');
            prev.1.push_str(rest.trim());
            continue;
        }
        logical.push((line_no, trimmed.to_owned()));
    }
    logical
}

fn parse_source_value(tokens: &[&str], line: usize, name: &str) -> Result<f64, EcadError> {
    let Some(fourth) = tokens.get(3).copied() else {
        return Err(EcadError::SpiceParse {
            line,
            reason: format!("source '{name}' missing value token"),
        });
    };
    let val_tok = if fourth.eq_ignore_ascii_case("dc") {
        tokens.get(4).copied().ok_or_else(|| EcadError::SpiceParse {
            line,
            reason: format!("source '{name}' missing DC value after 'DC'"),
        })?
    } else {
        fourth
    };
    parse_eng_value(val_tok).map_err(|err| EcadError::SpiceParse {
        line,
        reason: format!("source '{name}': {err}"),
    })
}

fn parse_passive_value(tokens: &[&str], line: usize, name: &str) -> Result<f64, EcadError> {
    let val_tok = tokens.get(3).copied().ok_or_else(|| EcadError::SpiceParse {
        line,
        reason: format!("component '{name}' missing value token"),
    })?;
    parse_eng_value(val_tok).map_err(|err| EcadError::SpiceParse {
        line,
        reason: format!("component '{name}': {err}"),
    })
}

fn parse_meta_comment(
    line_text: &str,
    ratings: &mut BTreeMap<String, f64>,
    vfs: &mut BTreeMap<String, f64>,
) {
    let body = line_text.trim_start_matches('*').trim();
    let tokens: Vec<&str> = body.split_whitespace().collect();
    let (Some(tag), Some(name), Some(val_str)) = (tokens.first(), tokens.get(1), tokens.get(2))
    else {
        return;
    };
    if *tag == "@prating"
        && let Ok(val) = parse_eng_value(val_str)
    {
        let _prev = ratings.insert((*name).to_ascii_uppercase(), val);
    } else if *tag == "@vf"
        && let Ok(val) = parse_eng_value(val_str)
    {
        let _prev = vfs.insert((*name).to_ascii_uppercase(), val);
    }
}

pub fn lift_spice(text: &str) -> Result<(Circuit, LiftReport), EcadError> {
    let logical_lines = join_continuations(text);
    let mut title = String::new();
    let mut title_seen = false;
    let mut comment_count = 0usize;
    let mut control_cards = Vec::new();
    let mut skipped = Vec::new();
    let mut ratings: BTreeMap<String, f64> = BTreeMap::new();
    let mut vfs: BTreeMap<String, f64> = BTreeMap::new();
    let mut pending: Vec<Component> = Vec::new();
    for (line_no, line_text) in logical_lines {
        if line_text.is_empty() {
            continue;
        }
        if !title_seen {
            title_seen = true;
            if line_text.starts_with('*') {
                title = line_text.trim_start_matches('*').trim().to_owned();
                comment_count = comment_count.saturating_add(1);
                continue;
            }
            if !line_text.starts_with('.') {
                title = line_text.clone();
                continue;
            }
            title = "Untitled".to_owned();
        }
        if line_text.starts_with('*') {
            comment_count = comment_count.saturating_add(1);
            parse_meta_comment(&line_text, &mut ratings, &mut vfs);
            continue;
        }
        if line_text.starts_with('.') {
            let lower = line_text.to_ascii_lowercase();
            let directive = lower.split_whitespace().next().unwrap_or("");
            if directive == ".op" || directive == ".end" {
                control_cards.push(line_text.clone());
                if directive == ".end" {
                    break;
                }
            } else {
                skipped.push(SkippedCard {
                    line: line_no,
                    card: line_text.clone(),
                    reason: format!("unsupported control directive '{directive}'"),
                });
            }
            continue;
        }
        let tokens: Vec<&str> = line_text.split_whitespace().collect();
        let Some(name) = tokens.first().copied() else {
            continue;
        };
        let Some(prefix) = name.chars().next() else {
            continue;
        };
        let upper_prefix = prefix.to_ascii_uppercase();
        if !matches!(upper_prefix, 'R' | 'C' | 'L' | 'V' | 'I' | 'D') {
            skipped.push(SkippedCard {
                line: line_no,
                card: line_text.clone(),
                reason: format!("unsupported card prefix '{upper_prefix}'"),
            });
            continue;
        }
        let (Some(n_pos), Some(n_neg)) = (tokens.get(1).copied(), tokens.get(2).copied()) else {
            return Err(EcadError::SpiceParse {
                line: line_no,
                reason: format!("component '{name}' requires two nodes"),
            });
        };
        let comp = match upper_prefix {
            'R' => {
                let val = parse_passive_value(&tokens, line_no, name)?;
                Component::resistor(name, n_pos, n_neg, val, None)?
            }
            'C' => {
                let val = parse_passive_value(&tokens, line_no, name)?;
                Component::capacitor(name, n_pos, n_neg, val)?
            }
            'L' => {
                let val = parse_passive_value(&tokens, line_no, name)?;
                Component::inductor(name, n_pos, n_neg, val)?
            }
            'V' => {
                let val = parse_source_value(&tokens, line_no, name)?;
                Component::voltage_source(name, n_pos, n_neg, val)?
            }
            'I' => {
                let val = parse_source_value(&tokens, line_no, name)?;
                Component::current_source(name, n_pos, n_neg, val)?
            }
            _ => {
                let model = tokens.get(3).copied().ok_or_else(|| EcadError::SpiceParse {
                    line: line_no,
                    reason: format!("diode '{name}' missing model token"),
                })?;
                Component::diode(name, n_pos, n_neg, model, 0.7)?
            }
        };
        pending.push(comp);
    }
    if title.is_empty() {
        return Err(EcadError::SpiceParse {
            line: 1,
            reason: "empty SPICE deck".to_owned(),
        });
    }
    let mut circuit = Circuit::new(title.clone());
    for mut comp in pending {
        let key = comp.name.to_ascii_uppercase();
        if comp.kind == ComponentKind::Resistor
            && let Some(rating) = ratings.get(&key).copied()
        {
            comp.power_rating_w = Some(rating);
        }
        if comp.kind == ComponentKind::Diode
            && let Some(vf) = vfs.get(&key).copied()
        {
            comp.value = vf;
        }
        circuit.add(comp)?;
    }
    let node_count = circuit.node_names().len();
    let lifted_count = circuit.components.len();
    let report = LiftReport {
        title,
        lifted_count,
        comment_count,
        control_cards,
        skipped,
        node_count,
    };
    Ok((circuit, report))
}

pub fn looks_spice(text: &str) -> Result<SpiceSummary, EcadError> {
    let line_count = text.lines().count();
    let (_circuit, report) = lift_spice(text)?;
    let has_op = report
        .control_cards
        .iter()
        .any(|c| c.to_ascii_lowercase().starts_with(".op"));
    let has_end = report
        .control_cards
        .iter()
        .any(|c| c.to_ascii_lowercase().starts_with(".end"));
    Ok(SpiceSummary {
        title: report.title,
        line_count,
        component_count: report.lifted_count,
        comment_count: report.comment_count,
        has_op,
        has_end,
        unrecognized_count: report.skipped.len(),
    })
}

pub fn write_spice(
    fs: &mut impl Fs,
    path: &str,
    circuit: &Circuit,
) -> Result<[u8; 32], EcadError> {
    let deck = emit_spice(circuit)?;
    let bytes = deck.as_bytes();
    let digest = *blake3::hash(bytes).as_bytes();
    fs.write_atomic(path, bytes)?;
    Ok(digest)
}
