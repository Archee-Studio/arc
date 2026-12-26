use std::collections::BTreeMap;

use arc::Candidate;
use serde_json::{Value as Json, json};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BatchMode {
    Strict,
    Lenient,
}

pub(crate) type RowErrors = Vec<Option<String>>;
pub(crate) type BatchBuffers = (Vec<u8>, Vec<u8>, Vec<Vec<u8>>, RowErrors);

pub(crate) fn extract_number(val: &Json) -> Option<(f64, Option<&str>)> {
    if let Some(num) = val.as_f64() {
        return Some((num, None));
    }
    if let Some(obj) = val.as_object() {
        if let Some(num) = obj.get("value").and_then(Json::as_f64) {
            return Some((num, obj.get("unit").and_then(Json::as_str)));
        }
        if let Some(inner) = obj.get("Number").and_then(Json::as_object)
            && let Some(num) = inner.get("base").and_then(Json::as_f64)
        {
            return Some((num, inner.get("unit").and_then(Json::as_str)));
        }
    }
    None
}

fn extract_text(val: &Json) -> Option<&str> {
    val.as_str()
        .or_else(|| val.get("Text").and_then(Json::as_str))
}

fn fact_map(node: &Json) -> BTreeMap<&str, &Json> {
    let mut map = BTreeMap::new();
    if let Some(facts) = node.get("facts").and_then(Json::as_array) {
        for fact in facts {
            if let (Some(name), Some(val)) =
                (fact.get("name").and_then(Json::as_str), fact.get("value"))
            {
                map.insert(name, val);
            }
        }
    }
    map
}

fn to_kg(value: f64, unit: Option<&str>) -> f64 {
    match unit {
        Some("g") => value * 1e-3,
        Some("mg") => value * 1e-6,
        Some("t") => value * 1e3,
        Some("lb") => value * 0.453_592_37,
        _ => value,
    }
}

fn to_m3(value: f64, unit: Option<&str>) -> f64 {
    match unit {
        Some("mm^3" | "mm3") => value * 1e-9,
        Some("cm^3" | "cm3") => value * 1e-6,
        Some("L" | "l") => value * 1e-3,
        _ => value,
    }
}

fn parse_report(raw: &str) -> Result<Json, String> {
    serde_json::from_str(raw).map_err(|err| format!("failed to parse model report JSON: {err}"))
}

pub(crate) fn diagnostics_json(candidate: &Candidate) -> Result<String, String> {
    let report = parse_report(&candidate.json)?;
    let notes = report.get("notes").cloned().unwrap_or_else(|| json!([]));
    let suppressed = report
        .get("suppressed_cascades")
        .and_then(Json::as_u64)
        .unwrap_or(0);
    let entries: Vec<Json> = candidate
        .problems
        .iter()
        .map(|p| {
            json!({
                "code": p.cause.code(),
                "cause": p.cause,
                "severity": "error",
                "file": p.file,
                "line": p.line,
                "at": p.at,
                "message": p.message,
                "fix": p.fix,
            })
        })
        .collect();
    let payload = json!({
        "pass": candidate.passed,
        "unchecked": candidate.unchecked,
        "error_count": entries.len(),
        "suppressed_cascades": suppressed,
        "diagnostics": entries,
        "notes": notes,
    });
    serde_json::to_string(&payload).map_err(|err| format!("failed to serialize diagnostics: {err}"))
}

struct BomRow {
    part_type: String,
    material: Option<String>,
    code: Option<String>,
    qty: usize,
    unit_mass_kg: Option<f64>,
    instances: Vec<String>,
}

fn is_bom_item(node: &Json, facts: &BTreeMap<&str, &Json>, children: &[Json]) -> bool {
    let is_solid = node.get("solid").and_then(Json::as_bool).unwrap_or(false);
    let is_cut = node.get("cut").and_then(Json::as_bool).unwrap_or(false);
    if is_cut {
        return false;
    }
    let has_metadata = facts.contains_key("mass")
        || facts.contains_key("mass_kg")
        || facts.contains_key("code")
        || facts.contains_key("item_code")
        || facts.contains_key("bom_code");
    let has_solid_child = children.iter().any(|child| {
        child.get("solid").and_then(Json::as_bool).unwrap_or(false)
            && !child.get("cut").and_then(Json::as_bool).unwrap_or(false)
    });
    has_metadata || (is_solid && !has_solid_child)
}

fn collect_bom(node: &Json, rows: &mut BTreeMap<(String, String, String), BomRow>) {
    let children = node
        .get("nodes")
        .and_then(Json::as_array)
        .map_or(&[][..], Vec::as_slice);
    let facts = fact_map(node);
    if is_bom_item(node, &facts, children) {
        let part_type = node
            .get("of")
            .and_then(Json::as_str)
            .or_else(|| node.get("name").and_then(Json::as_str))
            .unwrap_or("part")
            .to_owned();
        let path = node
            .get("path")
            .and_then(Json::as_str)
            .or_else(|| node.get("name").and_then(Json::as_str))
            .unwrap_or("")
            .to_owned();
        let material = facts
            .get("material")
            .or_else(|| facts.get("stuff"))
            .and_then(|v| extract_text(v))
            .map(str::to_owned);
        let code = facts
            .get("code")
            .or_else(|| facts.get("item_code"))
            .or_else(|| facts.get("bom_code"))
            .and_then(|v| extract_text(v))
            .map(str::to_owned);
        let unit_mass_kg = facts
            .get("mass")
            .or_else(|| facts.get("mass_kg"))
            .and_then(|v| extract_number(v))
            .map(|(v, u)| to_kg(v, u));
        let count = node
            .get("poses")
            .and_then(Json::as_array)
            .map_or(1, |poses| poses.len().max(1));
        let key = (
            part_type.clone(),
            material.clone().unwrap_or_default(),
            code.clone().unwrap_or_default(),
        );
        let entry = rows.entry(key).or_insert_with(|| BomRow {
            part_type,
            material,
            code,
            qty: 0,
            unit_mass_kg,
            instances: Vec::new(),
        });
        entry.qty = entry.qty.saturating_add(count);
        if entry.unit_mass_kg.is_none() {
            entry.unit_mass_kg = unit_mass_kg;
        }
        entry.instances.push(path);
        return;
    }
    for child in children {
        collect_bom(child, rows);
    }
}

pub(crate) fn bom_json(candidate: &Candidate) -> Result<String, String> {
    let report = parse_report(&candidate.json)?;
    let Some(root) = report.get("design").and_then(|d| d.get("root")) else {
        return Err("model report missing design.root".to_owned());
    };
    let mut rows = BTreeMap::new();
    collect_bom(root, &mut rows);
    let mut total_qty = 0usize;
    let items: Vec<Json> = rows
        .into_values()
        .map(|row| {
            total_qty = total_qty.saturating_add(row.qty);
            json!({
                "of": row.part_type,
                "material": row.material,
                "code": row.code,
                "qty": row.qty,
                "unit_mass_kg": row.unit_mass_kg,
                "instances": row.instances,
            })
        })
        .collect();
    let payload = json!({
        "unique_parts": items.len(),
        "total_instances": total_qty,
        "items": items,
    });
    serde_json::to_string(&payload).map_err(|err| format!("failed to serialize BOM: {err}"))
}

fn collect_mass(node: &Json, items: &mut Vec<Json>, totals: &mut (f64, f64, usize, usize)) {
    let children = node
        .get("nodes")
        .and_then(Json::as_array)
        .map_or(&[][..], Vec::as_slice);
    let facts = fact_map(node);
    if is_bom_item(node, &facts, children) {
        totals.3 = totals.3.saturating_add(1);
        let mass_kg = facts
            .get("mass")
            .or_else(|| facts.get("mass_kg"))
            .and_then(|v| extract_number(v))
            .map(|(v, u)| to_kg(v, u));
        let volume_m3 = facts
            .get("volume")
            .or_else(|| facts.get("volume_mm3"))
            .and_then(|v| extract_number(v))
            .map(|(v, u)| to_m3(v, u));
        let count = node
            .get("poses")
            .and_then(Json::as_array)
            .map_or(1, |poses| poses.len().max(1));
        let factor = f64::from(u32::try_from(count).unwrap_or(u32::MAX));
        if let Some(m) = mass_kg {
            totals.0 += m * factor;
            totals.2 = totals.2.saturating_add(1);
        }
        if let Some(vol) = volume_m3 {
            totals.1 += vol * factor;
        }
        let path = node
            .get("path")
            .and_then(Json::as_str)
            .or_else(|| node.get("name").and_then(Json::as_str))
            .unwrap_or("");
        items.push(json!({
            "path": path,
            "qty": count,
            "mass_kg": mass_kg,
            "volume_m3": volume_m3,
        }));
        return;
    }
    for child in children {
        collect_mass(child, items, totals);
    }
}

pub(crate) fn mass_properties_json(candidate: &Candidate) -> Result<String, String> {
    let report = parse_report(&candidate.json)?;
    let Some(root) = report.get("design").and_then(|d| d.get("root")) else {
        return Err("model report missing design.root".to_owned());
    };
    let mut items = Vec::new();
    let mut totals = (0.0_f64, 0.0_f64, 0usize, 0usize);
    collect_mass(root, &mut items, &mut totals);
    let payload = json!({
        "total_mass_kg": totals.0,
        "total_volume_m3": totals.1,
        "parts_with_mass": totals.2,
        "parts_total": totals.3,
        "items": items,
    });
    serde_json::to_string(&payload)
        .map_err(|err| format!("failed to serialize mass properties: {err}"))
}

pub(crate) fn clashes_json(candidate: &Candidate) -> Result<String, String> {
    let report = parse_report(&candidate.json)?;
    let clashes = report.get("clashes").cloned().unwrap_or_else(|| json!([]));
    serde_json::to_string(&clashes).map_err(|err| format!("failed to serialize clashes: {err}"))
}

pub(crate) fn proofs_json(candidate: &Candidate) -> Result<String, String> {
    let report = parse_report(&candidate.json)?;
    let proofs = report.get("proofs").cloned().unwrap_or_else(|| json!([]));
    serde_json::to_string(&proofs).map_err(|err| format!("failed to serialize proofs: {err}"))
}

pub(crate) fn run_batch(
    experiment: &std::sync::Arc<arc::Experiment>,
    fixed: Vec<arc::Parameter>,
    series: &[arc::Column],
    outputs: &[(String, String)],
    mode: BatchMode,
) -> Result<BatchBuffers, (Option<usize>, String)> {
    let rows = experiment
        .samples(fixed, series)
        .map_err(|err| (None, err.to_string()))?;
    let count = rows.len();
    let mut passed = Vec::with_capacity(count);
    let mut unchecked = Vec::with_capacity(count * 8);
    let mut data: Vec<Vec<u8>> = outputs
        .iter()
        .map(|_| Vec::with_capacity(count * 8))
        .collect();
    let mut errors: RowErrors = Vec::with_capacity(count);
    for (index, row) in rows.enumerate() {
        let candidate = match row {
            Ok(candidate) => candidate,
            Err(err) => {
                if mode == BatchMode::Strict {
                    return Err((Some(index), err.to_string()));
                }
                passed.push(0);
                unchecked.extend_from_slice(&(-1_i64).to_ne_bytes());
                for column in &mut data {
                    column.extend_from_slice(&f64::NAN.to_ne_bytes());
                }
                errors.push(Some(err.to_string()));
                continue;
            }
        };
        let mut row_error: Option<String> = None;
        let mut values = Vec::with_capacity(outputs.len());
        for (path, unit) in outputs {
            match candidate.value(path, unit) {
                Ok(value) => values.push(value),
                Err(err) => {
                    if mode == BatchMode::Strict {
                        return Err((Some(index), err.to_string()));
                    }
                    if row_error.is_none() {
                        row_error = Some(err.to_string());
                    }
                    values.push(f64::NAN);
                }
            }
        }
        let feasible = candidate.passed && row_error.is_none();
        passed.push(u8::from(feasible));
        let skipped = i64::try_from(candidate.unchecked).unwrap_or(-1);
        unchecked.extend_from_slice(&skipped.to_ne_bytes());
        for (value, column) in values.into_iter().zip(&mut data) {
            column.extend_from_slice(&value.to_ne_bytes());
        }
        errors.push(row_error);
    }
    Ok((passed, unchecked, data, errors))
}
