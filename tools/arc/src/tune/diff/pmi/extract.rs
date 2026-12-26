use std::collections::BTreeSet;

use arc_design::{Design, Node, Value};
use arc_mesh::{PmiDatum, PmiFinish, PmiFit, PmiModel, PmiTolerance, PmiToleranceKind};

const AXIS_EPS: f64 = 1e-6;

fn field<'a>(fields: &'a [(String, Value)], name: &str) -> Option<&'a Value> {
    fields.iter().find(|(k, _)| k == name).map(|(_, v)| v)
}

fn parse_ra_text(raw: &str) -> Option<f64> {
    let trimmed = raw.trim();
    let tail = trimmed
        .strip_prefix("Ra")
        .or_else(|| trimmed.strip_prefix("ra"))
        .or_else(|| trimmed.strip_prefix("RA"))
        .unwrap_or(trimmed)
        .trim()
        .trim_start_matches('=')
        .trim();
    let token = tail.split_whitespace().next()?;
    let val = token.parse::<f64>().ok()?;
    (val.is_finite() && val > 0.0).then_some(val)
}

fn parse_datum_refs(raw: &str) -> Vec<String> {
    raw.split(['|', ',', ' ', ';'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

fn modifier_of(fields: &[(String, Value)]) -> Option<String> {
    if let Some(m) = field(fields, "modifier").and_then(Value::text)
        && !m.trim().is_empty()
    {
        return Some(m.trim().to_owned());
    }
    match field(fields, "material").and_then(Value::text) {
        Some("most") => Some("MMC".to_owned()),
        Some("least") => Some("LMC".to_owned()),
        Some(other) if !other.is_empty() => Some(other.to_owned()),
        _ => None,
    }
}

fn pose_axis(node: &Node) -> Option<[f64; 3]> {
    let pose = node.poses.first()?;
    let a = pose.x.cross(pose.y);
    let len = a.size();
    if len > AXIS_EPS {
        let u = a * (1.0 / len);
        Some([u.x, u.y, u.z])
    } else {
        Some([0.0, 0.0, 1.0])
    }
}

fn feature_target(node: &Node, fields: &[(String, Value)]) -> String {
    match field(fields, "face").and_then(Value::text) {
        Some(face) if !face.trim().is_empty() => {
            if face.starts_with(&node.path) {
                face.to_owned()
            } else {
                format!("{}.{}", node.path, face)
            }
        }
        _ => node.path.clone(),
    }
}

fn extract_cad_mark(node: &Node, fields: &[(String, Value)], model: &mut PmiModel) {
    let feature_path = feature_target(node, fields);
    if let Some(label) = field(fields, "datum").and_then(Value::text)
        && !label.trim().is_empty()
    {
        model.datums.push(PmiDatum {
            label: label.trim().to_owned(),
            feature_path: feature_path.clone(),
            axis: pose_axis(node),
        });
    }
    if let Some(tol_name) = field(fields, "tolerance").and_then(Value::text)
        && let Some(kind) = PmiToleranceKind::from_label(tol_name)
        && let Some(val_q) = field(fields, "value").and_then(Value::number)
        && val_q.base.is_finite()
    {
        let datum_refs = field(fields, "to")
            .and_then(Value::text)
            .map(parse_datum_refs)
            .unwrap_or_default();
        model.tolerances.push(PmiTolerance {
            kind,
            feature_path: feature_path.clone(),
            value_mm: val_q.base,
            datum_refs,
            modifier: modifier_of(fields),
        });
    }
    if let Some(ra_q) = field(fields, "ra").and_then(Value::number)
        && ra_q.base.is_finite()
        && ra_q.base > 0.0
    {
        model.finishes.push(PmiFinish {
            feature_path,
            ra_um: ra_q.base,
        });
    }
}

fn extract_node_cad(node: &Node, fields: &[(String, Value)], model: &mut PmiModel) {
    if let Some(Value::List(marks)) = field(fields, "marks") {
        for item in marks {
            if let Value::Record(mfields) = item {
                extract_cad_mark(node, mfields, model);
            }
        }
    }
    for key in ["roughness", "finish"] {
        if let Some(raw) = field(fields, key).and_then(Value::text)
            && let Some(ra_um) = parse_ra_text(raw)
        {
            model.finishes.push(PmiFinish {
                feature_path: node.path.clone(),
                ra_um,
            });
        }
    }
}

fn deduplicate_pmi(model: &mut PmiModel) {
    let mut seen_d = BTreeSet::new();
    model
        .datums
        .retain(|d| seen_d.insert((d.label.clone(), d.feature_path.clone())));
    let mut seen_f = BTreeSet::new();
    model
        .fits
        .retain(|f| seen_f.insert((f.feature_path.clone(), f.fit_code.clone())));
    let mut seen_ra = BTreeSet::new();
    model
        .finishes
        .retain(|f| seen_ra.insert(f.feature_path.clone()));
}

#[must_use]
pub fn extract_pmi(design: &Design) -> PmiModel {
    let mut model = PmiModel::default();
    for node in design.root.walk() {
        for fact in &node.facts {
            if fact.hidden {
                continue;
            }
            match &fact.value {
                Value::Number(qty) => {
                    if let (Some(fit_code), Some(limits)) = (&qty.fit, qty.fit_limits()) {
                        model.fits.push(PmiFit {
                            feature_path: format!("{}.{}", node.path, fact.name),
                            nominal_mm: qty.base,
                            fit_code: fit_code.clone(),
                            lower_mm: limits.lower_mm,
                            upper_mm: limits.upper_mm,
                        });
                    }
                    if matches!(fact.name.as_str(), "ra" | "ra_um")
                        && qty.base.is_finite()
                        && qty.base > 0.0
                    {
                        model.finishes.push(PmiFinish {
                            feature_path: node.path.clone(),
                            ra_um: qty.base,
                        });
                    }
                }
                Value::Text(text) if fact.name == "datum" && !text.trim().is_empty() => {
                    model.datums.push(PmiDatum {
                        label: text.trim().to_owned(),
                        feature_path: node.path.clone(),
                        axis: pose_axis(node),
                    });
                }
                Value::Record(fields) if fact.name == "cad" => {
                    extract_node_cad(node, fields, &mut model);
                }
                _ => {}
            }
        }
    }
    deduplicate_pmi(&mut model);
    model
}
