use std::collections::{BTreeMap, BTreeSet};

use arc_syntax::{Expr, ExprKind, Join, Member, Part, Place, Unit};
use serde::{Deserialize, Serialize};

use super::SealError;
use super::hash::parse_file;
use super::merge::{render_expr, render_member};

const ENVELOPE_EPS_MM: f64 = 1e-6;
const FLOAT_EPS: f64 = 1e-9;
const LENGTH_DIMS: [i16; 5] = [6, 0, 0, 0, 0];
const METADATA_FIELDS: [&str; 3] = ["cad", "dossier", "about"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PortKind {
    Input,
    Output,
    Join,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PortSignature {
    pub part: String,
    pub name: String,
    pub kind: PortKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nominal: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nominal_mm: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fit: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tolerance: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when_guard: Option<String>,
    pub required: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct EnvelopeMm {
    pub min: [f64; 3],
    pub max: [f64; 3],
}

impl EnvelopeMm {
    #[must_use]
    pub fn size(&self) -> [f64; 3] {
        [
            self.max[0] - self.min[0],
            self.max[1] - self.min[1],
            self.max[2] - self.min[2],
        ]
    }

    #[must_use]
    pub fn is_valid(&self) -> bool {
        self.min.iter().all(|v| v.is_finite())
            && self.max.iter().all(|v| v.is_finite())
            && self
                .min
                .iter()
                .zip(self.max.iter())
                .all(|(lo, hi)| hi >= lo)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SemverImpact {
    Patch,
    Minor,
    Major,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BreakingChange {
    pub part: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub member: Option<String>,
    pub impact: SemverImpact,
    pub reason: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BreakingReport {
    pub impact: SemverImpact,
    pub changes: Vec<BreakingChange>,
    pub old_ports: Vec<PortSignature>,
    pub new_ports: Vec<PortSignature>,
}

pub fn extract_port_signatures(source: &str) -> Result<Vec<PortSignature>, SealError> {
    let file = parse_file(source)?;
    Ok(extract_file_ports(&file.parts))
}

pub fn classify_breaking(
    old: &str,
    new: &str,
    old_env: Option<&EnvelopeMm>,
    new_env: Option<&EnvelopeMm>,
) -> Result<BreakingReport, SealError> {
    let old_file = parse_file(old)?;
    let new_file = parse_file(new)?;
    let old_ports = extract_file_ports(&old_file.parts);
    let new_ports = extract_file_ports(&new_file.parts);

    let old_parts: BTreeSet<&str> = old_file
        .parts
        .iter()
        .map(|p| p.name.text.as_str())
        .collect();
    let new_parts: BTreeSet<&str> = new_file
        .parts
        .iter()
        .map(|p| p.name.text.as_str())
        .collect();

    let mut changes = Vec::new();

    for &name in &old_parts {
        if !new_parts.contains(name) {
            changes.push(BreakingChange {
                part: name.to_owned(),
                member: None,
                impact: SemverImpact::Major,
                reason: "part removed".to_owned(),
            });
        }
    }
    for &name in &new_parts {
        if !old_parts.contains(name) {
            changes.push(BreakingChange {
                part: name.to_owned(),
                member: None,
                impact: SemverImpact::Minor,
                reason: "part added".to_owned(),
            });
        }
    }

    let old_map = index_ports(&old_ports);
    let new_map = index_ports(&new_ports);
    for (&key, &old_port) in &old_map {
        if !old_parts.contains(key.0) || !new_parts.contains(key.0) {
            continue;
        }
        let Some(&new_port) = new_map.get(&key) else {
            changes.push(BreakingChange {
                part: old_port.part.clone(),
                member: Some(old_port.name.clone()),
                impact: SemverImpact::Major,
                reason: format!("{} removed", kind_label(old_port.kind)),
            });
            continue;
        };
        compare_ports(old_port, new_port, &mut changes);
    }
    for (&key, &new_port) in &new_map {
        if !old_parts.contains(key.0) || !new_parts.contains(key.0) || old_map.contains_key(&key) {
            continue;
        }
        let (impact, reason) = match new_port.kind {
            PortKind::Input if new_port.required => {
                (SemverImpact::Major, "required input added".to_owned())
            }
            PortKind::Input => (SemverImpact::Minor, "optional input added".to_owned()),
            PortKind::Output => (SemverImpact::Minor, "output added".to_owned()),
            PortKind::Join => (SemverImpact::Major, "join interface added".to_owned()),
        };
        changes.push(BreakingChange {
            part: new_port.part.clone(),
            member: Some(new_port.name.clone()),
            impact,
            reason,
        });
    }

    match (old_env, new_env) {
        (Some(before), Some(after)) => {
            if !before.is_valid() || !after.is_valid() {
                changes.push(BreakingChange {
                    part: "*".to_owned(),
                    member: None,
                    impact: SemverImpact::Major,
                    reason: "invalid envelope bounds".to_owned(),
                });
            } else {
                let old_size = before.size();
                let new_size = after.size();
                for ((old_d, new_d), axis) in
                    old_size.iter().zip(new_size.iter()).zip(["X", "Y", "Z"])
                {
                    let growth = new_d - old_d;
                    if !growth.is_finite() || growth > ENVELOPE_EPS_MM {
                        changes.push(BreakingChange {
                            part: "*".to_owned(),
                            member: None,
                            impact: SemverImpact::Major,
                            reason: format!(
                                "envelope grew along {axis} axis from {old_d:.3} mm to {new_d:.3} mm"
                            ),
                        });
                    }
                }
            }
        }
        (Some(_), None) => {
            changes.push(BreakingChange {
                part: "*".to_owned(),
                member: None,
                impact: SemverImpact::Major,
                reason: "envelope removed".to_owned(),
            });
        }
        (None, Some(after)) if !after.is_valid() => {
            changes.push(BreakingChange {
                part: "*".to_owned(),
                member: None,
                impact: SemverImpact::Major,
                reason: "invalid envelope bounds".to_owned(),
            });
        }
        _ => {}
    }

    let impact = changes
        .iter()
        .map(|change| change.impact)
        .max()
        .unwrap_or(SemverImpact::Patch);

    Ok(BreakingReport {
        impact,
        changes,
        old_ports,
        new_ports,
    })
}

fn kind_label(kind: PortKind) -> &'static str {
    match kind {
        PortKind::Input => "input",
        PortKind::Output => "output",
        PortKind::Join => "join",
    }
}

fn opt_f64_differs(a: Option<f64>, b: Option<f64>) -> bool {
    match (a, b) {
        (None, None) => false,
        (Some(x), Some(y)) => !x.is_finite() || !y.is_finite() || (x - y).abs() > FLOAT_EPS,
        _ => true,
    }
}

fn compare_ports(old: &PortSignature, new: &PortSignature, changes: &mut Vec<BreakingChange>) {
    let push = |out: &mut Vec<BreakingChange>, impact: SemverImpact, reason: String| {
        out.push(BreakingChange {
            part: new.part.clone(),
            member: Some(new.name.clone()),
            impact,
            reason,
        });
    };
    if old.kind == PortKind::Join {
        if old.kind_type != new.kind_type {
            push(
                changes,
                SemverImpact::Major,
                "join interface changed".to_owned(),
            );
        }
        return;
    }
    if old.kind_type != new.kind_type {
        push(changes, SemverImpact::Major, "type changed".to_owned());
    }
    if old.unit != new.unit {
        push(changes, SemverImpact::Major, "unit changed".to_owned());
    }
    if old.fit != new.fit {
        push(changes, SemverImpact::Major, "fit changed".to_owned());
    }
    if old.tolerance != new.tolerance {
        push(changes, SemverImpact::Major, "tolerance changed".to_owned());
    }
    if !old.required && new.required {
        push(
            changes,
            SemverImpact::Major,
            "input became required".to_owned(),
        );
    } else if old.required && !new.required {
        push(
            changes,
            SemverImpact::Minor,
            "input became optional".to_owned(),
        );
    } else if opt_f64_differs(old.nominal, new.nominal) {
        let label = match old.kind {
            PortKind::Input => "input default changed",
            PortKind::Output => "output nominal changed",
            PortKind::Join => "join changed",
        };
        push(changes, SemverImpact::Minor, label.to_owned());
    }
}

fn extract_file_ports(parts: &[Part]) -> Vec<PortSignature> {
    let mut out = Vec::new();
    for part in parts {
        let mut joins = Vec::new();
        collect_part_ports(part, &part.members, None, &mut joins, &mut out);
        joins.sort_by(|a, b| {
            a.0.cmp(&b.0)
                .then_with(|| a.1.cmp(&b.1))
                .then_with(|| a.2.cmp(&b.2))
        });
        let mut join_counts: BTreeMap<(String, Option<String>), usize> = BTreeMap::new();
        for (base, guard, rendered) in joins {
            let count = join_counts
                .entry((base.clone(), guard.clone()))
                .or_insert(0);
            let name = if *count == 0 {
                base
            } else {
                format!("{base}#{count}")
            };
            *count = count.saturating_add(1);
            out.push(PortSignature {
                part: part.name.text.clone(),
                name,
                kind: PortKind::Join,
                kind_type: Some(rendered),
                nominal: None,
                nominal_mm: None,
                unit: None,
                fit: None,
                tolerance: None,
                when_guard: guard,
                required: false,
            });
        }
    }
    sort_ports(&mut out);
    out
}

fn sort_ports(ports: &mut [PortSignature]) {
    ports.sort_by(|a, b| {
        a.part
            .cmp(&b.part)
            .then_with(|| a.kind.cmp(&b.kind))
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.when_guard.cmp(&b.when_guard))
            .then_with(|| a.kind_type.cmp(&b.kind_type))
    });
}

type PortKey<'a> = (&'a str, PortKind, &'a str, Option<&'a str>);

fn index_ports(ports: &[PortSignature]) -> BTreeMap<PortKey<'_>, &PortSignature> {
    let mut map = BTreeMap::new();
    for port in ports {
        map.insert(
            (
                port.part.as_str(),
                port.kind,
                port.name.as_str(),
                port.when_guard.as_deref(),
            ),
            port,
        );
    }
    map
}

fn collect_part_ports(
    part: &Part,
    members: &[Member],
    when_guard: Option<&str>,
    joins: &mut Vec<(String, Option<String>, String)>,
    out: &mut Vec<PortSignature>,
) {
    for member in members {
        match member {
            Member::In(input) => {
                let meta = input
                    .value
                    .as_ref()
                    .map_or_else(ExprMeta::default, extract_expr_meta);
                out.push(PortSignature {
                    part: part.name.text.clone(),
                    name: input.name.text.clone(),
                    kind: PortKind::Input,
                    kind_type: input.kind.as_ref().map(|k| k.text.clone()),
                    nominal: meta.nominal,
                    nominal_mm: meta.nominal_mm,
                    unit: meta.unit.map(|u| u.name),
                    fit: meta.fit,
                    tolerance: meta.tolerance,
                    when_guard: when_guard.map(str::to_owned),
                    required: input.value.is_none(),
                });
            }
            Member::Set(field) => {
                if METADATA_FIELDS.contains(&field.name.text.as_str()) {
                    continue;
                }
                let meta = extract_expr_meta(&field.value);
                out.push(PortSignature {
                    part: part.name.text.clone(),
                    name: field.name.text.clone(),
                    kind: PortKind::Output,
                    kind_type: None,
                    nominal: meta.nominal,
                    nominal_mm: meta.nominal_mm,
                    unit: meta.unit.map(|u| u.name),
                    fit: meta.fit,
                    tolerance: meta.tolerance,
                    when_guard: when_guard.map(str::to_owned),
                    required: false,
                });
            }
            Member::Join(join) => {
                joins.push((
                    join_name(join),
                    when_guard.map(str::to_owned),
                    render_member(member),
                ));
            }
            Member::When {
                cond,
                members: inner,
                ..
            } => {
                let rendered = render_expr(cond);
                let combined = match when_guard {
                    None => rendered,
                    Some(prev) => format!("({prev}) && ({rendered})"),
                };
                collect_part_ports(part, inner, Some(&combined), joins, out);
            }
            Member::Let(_) | Member::Seal(_) | Member::Check { .. } => {}
        }
    }
}

fn join_name(join: &Join) -> String {
    let chain = join
        .chain
        .iter()
        .map(arc_syntax::Path::text)
        .collect::<Vec<_>>()
        .join(",");
    let host = join
        .host
        .as_ref()
        .map(|(place, path)| {
            let kw = match place {
                Place::On => "on",
                Place::In => "in",
                Place::Through => "through",
            };
            format!(" {kw} {}", path.text())
        })
        .unwrap_or_default();
    format!("join:{chain}{host}")
}

#[derive(Default)]
struct ExprMeta {
    nominal: Option<f64>,
    nominal_mm: Option<f64>,
    unit: Option<Unit>,
    fit: Option<String>,
    tolerance: Option<String>,
}

fn length_mm(value: f64, unit: Option<&Unit>) -> Option<f64> {
    let unit = unit?;
    (unit.dims == LENGTH_DIMS && !unit.is_affine()).then(|| unit.to_base(value))
}

fn extract_expr_meta(expr: &Expr) -> ExprMeta {
    match &expr.kind {
        ExprKind::Number { value, unit, fit } => ExprMeta {
            nominal: Some(*value),
            nominal_mm: length_mm(*value, unit.as_ref()),
            unit: unit.clone(),
            fit: fit.clone(),
            tolerance: None,
        },
        ExprKind::Negate(inner) => {
            let mut meta = extract_expr_meta(inner);
            meta.nominal = meta.nominal.map(|v| -v);
            meta.nominal_mm = meta.nominal_mm.map(|v| -v);
            meta
        }
        ExprKind::Tolerance {
            nominal,
            upper,
            lower,
            symmetric,
        } => {
            let mut meta = extract_expr_meta(nominal);
            meta.tolerance = Some(if *symmetric {
                format!("+-{}", render_expr(upper))
            } else {
                format!("+{}/{}", render_expr(upper), render_expr(lower))
            });
            meta
        }
        ExprKind::Convert { value, unit } => {
            let mut meta = extract_expr_meta(value);
            if let Some(raw) = meta.nominal {
                if let Some(src) = &meta.unit
                    && src.dims == unit.dims
                    && !src.is_affine()
                    && !unit.is_affine()
                {
                    let base = src.to_base(raw);
                    meta.nominal = Some(unit.from_base(base));
                    meta.nominal_mm = (unit.dims == LENGTH_DIMS).then_some(base);
                } else {
                    meta.nominal_mm = length_mm(raw, Some(unit));
                }
            }
            meta.unit = Some(unit.clone());
            meta
        }
        _ => ExprMeta::default(),
    }
}

#[cfg(test)]
#[path = "breaking.test.rs"]
mod tests;
