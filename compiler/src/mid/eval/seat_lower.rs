use std::collections::BTreeMap;

use arc_kernel::geom::GeomError;
use arc_kernel::geom::seat_solver::{
    SeatKind, SeatPartSpec, SeatSolution, SpanCheckSpec, solve_seat_assembly,
};
use arc_kernel::units::Dims;

use crate::mid::eval::error::EvalError;
use crate::mid::eval::ops::lit::i64_to_f64;
use crate::mid::eval::rational::rational_to_f64;
use crate::mid::eval::value::{EvaluatedPart, Value};

#[derive(Debug, Clone, PartialEq, Default)]
pub struct LoweredSeatAssembly {
    pub parts: Vec<SeatPartSpec>,
    pub span_checks: Vec<SpanCheckSpec>,
}

pub fn extract_seat_assembly(root: &EvaluatedPart) -> Result<LoweredSeatAssembly, EvalError> {
    let mut raw_parts = Vec::new();
    let mut raw_checks = Vec::new();
    let mut path_to_id = BTreeMap::new();
    let mut used_ids = BTreeMap::new();

    collect_seat_nodes(
        root,
        None,
        &mut raw_parts,
        &mut raw_checks,
        &mut path_to_id,
        &mut used_ids,
    )?;

    let mut parts = Vec::with_capacity(raw_parts.len());
    for (part_id, part) in raw_parts {
        let width_along_axis_m = get_length_m(&part.fields, "width_along_axis")
            .or_else(|| get_length_m(&part.fields, "width_along_axis_m"))
            .or_else(|| get_length_m(&part.fields, "width"))
            .unwrap_or(0.0);
        let datums_local = extract_datums(&part.fields)?;
        let anchored_offset_m = get_length_m(&part.fields, "anchored_offset")
            .or_else(|| get_length_m(&part.fields, "anchored_offset_m"));
        let seat = match part.fields.get("seat_spec").or_else(|| part.fields.get("seat")) {
            Some(Value::PartInstance(rec)) => Some(parse_seat_kind(&part_id, &rec.fields, &path_to_id)?),
            Some(other) => {
                return Err(EvalError::TypeMismatch {
                    expected: "Seat record",
                    actual: other.kind_name(),
                });
            }
            None => None,
        };
        parts.push(SeatPartSpec {
            part_id,
            width_along_axis_m,
            datums_local,
            seat,
            anchored_offset_m,
        });
    }

    let mut span_checks = Vec::with_capacity(raw_checks.len());
    for (fallback_name, rec) in raw_checks {
        span_checks.push(parse_span_check(&fallback_name, &rec.fields, &path_to_id)?);
    }

    Ok(LoweredSeatAssembly { parts, span_checks })
}

pub fn lower_and_solve_seats(root: &EvaluatedPart) -> Result<SeatSolution, EvalError> {
    let lowered = extract_seat_assembly(root)?;
    Ok(solve_seat_assembly(&lowered.parts, &lowered.span_checks)?)
}

fn collect_seat_nodes<'a>(
    part: &'a EvaluatedPart,
    binding_key: Option<&str>,
    raw_parts: &mut Vec<(String, &'a EvaluatedPart)>,
    raw_checks: &mut Vec<(String, &'a EvaluatedPart)>,
    path_to_id: &mut BTreeMap<String, String>,
    used_ids: &mut BTreeMap<String, usize>,
) -> Result<(), EvalError> {
    if is_seat_part(part) {
        let preferred = get_str(&part.fields, "part_id")
            .map(str::to_owned)
            .or_else(|| binding_key.map(str::to_owned))
            .unwrap_or_else(|| part.part_name.to_ascii_lowercase());
        let part_id = if used_ids.contains_key(&preferred) {
            part.path.clone()
        } else {
            preferred
        };
        let _ = used_ids.insert(part_id.clone(), 1);
        let _ = path_to_id.insert(part.path.clone(), part_id.clone());
        let _ = path_to_id.insert(part_id.clone(), part_id.clone());
        if let Some(key) = binding_key {
            let _ = path_to_id.entry(key.to_owned()).or_insert_with(|| part_id.clone());
        }
        raw_parts.push((part_id, part));
    }

    for (key, val) in &part.fields {
        match val {
            Value::PartInstance(rec) if is_span_check_record(rec) => {
                let name = get_str(&rec.fields, "name")
                    .unwrap_or(key.as_str())
                    .to_owned();
                raw_checks.push((name, rec.as_ref()));
            }
            Value::List(items) if matches!(key.as_str(), "span_checks" | "spans") => {
                for (idx, item) in items.iter().enumerate() {
                    if let Value::PartInstance(rec) = item
                        && is_span_check_record(rec)
                    {
                        let name = get_str(&rec.fields, "name")
                            .map(str::to_owned)
                            .unwrap_or_else(|| format!("{key}_{idx}"));
                        raw_checks.push((name, rec.as_ref()));
                    }
                }
            }
            _ => {}
        }
    }

    for (key, child) in &part.children {
        if is_metadata_child(key, &child.part_name) {
            continue;
        }
        collect_seat_nodes(
            child,
            Some(key.as_str()),
            raw_parts,
            raw_checks,
            path_to_id,
            used_ids,
        )?;
    }
    Ok(())
}

fn is_seat_part(part: &EvaluatedPart) -> bool {
    part.fields.contains_key("seat_spec")
        || part.fields.contains_key("seat")
        || part.fields.contains_key("anchored_offset")
        || part.fields.contains_key("anchored_offset_m")
        || part.fields.contains_key("datums")
}

fn is_span_check_record(rec: &EvaluatedPart) -> bool {
    rec.part_name.eq_ignore_ascii_case("SpanCheck")
        || (rec.fields.contains_key("actual_span")
            || rec.fields.contains_key("actual_span_m"))
            && ((rec.fields.contains_key("member_a") && rec.fields.contains_key("member_b"))
                || (rec.fields.contains_key("member_a_host")
                    && rec.fields.contains_key("member_b_host")))
}

fn is_metadata_child(key: &str, part_name: &str) -> bool {
    let lower_key = key.to_ascii_lowercase();
    let lower_name = part_name.to_ascii_lowercase();
    if matches!(
        lower_key.as_str(),
        "seat_spec" | "seat" | "datums" | "cad" | "span_checks" | "spans"
    ) {
        return true;
    }
    matches!(
        lower_name.as_str(),
        "seat"
            | "datums"
            | "spancheck"
            | "cad"
            | "material"
            | "finish"
            | "pose"
            | "motion"
            | "sheet"
            | "breakout"
            | "medium"
            | "thread"
            | "helix"
            | "rolling"
    )
}

fn extract_datums(fields: &BTreeMap<String, Value>) -> Result<BTreeMap<String, f64>, EvalError> {
    let mut out = BTreeMap::new();
    let Some(val) = fields.get("datums") else {
        return Ok(out);
    };
    let Value::PartInstance(rec) = val else {
        return Err(EvalError::TypeMismatch {
            expected: "Datums record",
            actual: val.kind_name(),
        });
    };
    for (name, datum_val) in &rec.fields {
        let offset_m = value_to_length_m(datum_val).ok_or(EvalError::TypeMismatch {
            expected: "length quantity",
            actual: datum_val.kind_name(),
        })?;
        let _ = out.insert(name.clone(), offset_m);
    }
    Ok(out)
}

fn parse_seat_kind(
    target: &str,
    fields: &BTreeMap<String, Value>,
    path_to_id: &BTreeMap<String, String>,
) -> Result<SeatKind, EvalError> {
    let kind = req_str(target, fields, "kind")?.to_ascii_lowercase();
    match kind.as_str() {
        "in_bore_against_shoulder" => Ok(SeatKind::InBoreAgainstShoulder {
            bore_host: resolve_host(req_str(target, fields, "bore_host")?, path_to_id),
            bore_datum: req_str(target, fields, "bore_datum")?.to_owned(),
            shoulder_host: resolve_host(req_str(target, fields, "shoulder_host")?, path_to_id),
            shoulder_datum: req_str(target, fields, "shoulder_datum")?.to_owned(),
            axial_clearance_m: get_length_m(fields, "axial_clearance")
                .or_else(|| get_length_m(fields, "axial_clearance_m"))
                .unwrap_or(0.0),
        }),
        "flush_on_face" => Ok(SeatKind::FlushOnFace {
            host: resolve_host(req_str(target, fields, "host")?, path_to_id),
            face_datum: req_str(target, fields, "face_datum")?.to_owned(),
            standoff_m: get_length_m(fields, "standoff")
                .or_else(|| get_length_m(fields, "standoff_m"))
                .unwrap_or(0.0),
        }),
        "centered_between_faces" => Ok(SeatKind::CenteredBetweenFaces {
            host_a: resolve_host(req_str(target, fields, "host_a")?, path_to_id),
            datum_a: req_str(target, fields, "datum_a")?.to_owned(),
            host_b: resolve_host(req_str(target, fields, "host_b")?, path_to_id),
            datum_b: req_str(target, fields, "datum_b")?.to_owned(),
        }),
        "clamping_ring" => Ok(SeatKind::ClampingRing {
            cover_host: resolve_host(req_str(target, fields, "cover_host")?, path_to_id),
            cover_face: req_str(target, fields, "cover_face")?.to_owned(),
            ring_host: resolve_host(req_str(target, fields, "ring_host")?, path_to_id),
            ring_face: req_str(target, fields, "ring_face")?.to_owned(),
            gasket_m: get_length_m(fields, "gasket")
                .or_else(|| get_length_m(fields, "gasket_m"))
                .unwrap_or(0.0),
        }),
        "through_flange_bolt" => Ok(SeatKind::ThroughFlangeBolt {
            flange_host: resolve_host(req_str(target, fields, "flange_host")?, path_to_id),
            seat_face: req_str(target, fields, "seat_face")?.to_owned(),
            exit_face: req_str(target, fields, "exit_face")?.to_owned(),
            bolt_shank_len_m: get_length_m(fields, "bolt_shank_len")
                .or_else(|| get_length_m(fields, "bolt_shank_len_m"))
                .ok_or_else(|| EvalError::MissingField {
                    target: target.to_owned(),
                    field: "bolt_shank_len".to_owned(),
                })?,
            nut_stack_m: get_length_m(fields, "nut_stack")
                .or_else(|| get_length_m(fields, "nut_stack_m"))
                .unwrap_or(0.0),
        }),
        _ => Err(EvalError::Geom(GeomError::InvalidGeometry {
            detail: "unknown seat kind",
        })),
    }
}

fn parse_span_check(
    fallback_name: &str,
    fields: &BTreeMap<String, Value>,
    path_to_id: &BTreeMap<String, String>,
) -> Result<SpanCheckSpec, EvalError> {
    let name = get_str(fields, "name")
        .unwrap_or(fallback_name)
        .to_owned();
    let member_a = parse_member_pair(&name, fields, "member_a", "member_a_host", "member_a_datum", path_to_id)?;
    let member_b = parse_member_pair(&name, fields, "member_b", "member_b_host", "member_b_datum", path_to_id)?;
    let actual_span_m = get_length_m(fields, "actual_span")
        .or_else(|| get_length_m(fields, "actual_span_m"))
        .ok_or_else(|| EvalError::MissingField {
            target: name.clone(),
            field: "actual_span".to_owned(),
        })?;
    let tolerance_m = get_length_m(fields, "tolerance")
        .or_else(|| get_length_m(fields, "tolerance_m"))
        .unwrap_or(1e-6);
    Ok(SpanCheckSpec {
        name,
        member_a,
        member_b,
        actual_span_m,
        tolerance_m,
    })
}

fn parse_member_pair(
    target: &str,
    fields: &BTreeMap<String, Value>,
    list_key: &str,
    host_key: &str,
    datum_key: &str,
    path_to_id: &BTreeMap<String, String>,
) -> Result<(String, String), EvalError> {
    if let Some(Value::List(items)) = fields.get(list_key) {
        if let [Value::Text(h) | Value::Variant(h), Value::Text(d) | Value::Variant(d)] =
            items.as_slice()
        {
            return Ok((resolve_host(h, path_to_id), d.clone()));
        }
        return Err(EvalError::TypeMismatch {
            expected: "two-element [host, datum] text list",
            actual: "list",
        });
    }
    let host = req_str(target, fields, host_key)?;
    let datum = req_str(target, fields, datum_key)?;
    Ok((resolve_host(host, path_to_id), datum.to_owned()))
}

fn resolve_host(raw: &str, path_to_id: &BTreeMap<String, String>) -> String {
    path_to_id
        .get(raw)
        .cloned()
        .unwrap_or_else(|| raw.to_owned())
}

fn get_str<'a>(fields: &'a BTreeMap<String, Value>, key: &str) -> Option<&'a str> {
    match fields.get(key) {
        Some(Value::Text(s) | Value::Variant(s)) => Some(s.as_str()),
        _ => None,
    }
}

fn req_str<'a>(
    target: &str,
    fields: &'a BTreeMap<String, Value>,
    key: &str,
) -> Result<&'a str, EvalError> {
    get_str(fields, key).ok_or_else(|| EvalError::MissingField {
        target: target.to_owned(),
        field: key.to_owned(),
    })
}

fn get_length_m(fields: &BTreeMap<String, Value>, key: &str) -> Option<f64> {
    fields.get(key).and_then(value_to_length_m)
}

fn value_to_length_m(val: &Value) -> Option<f64> {
    match val {
        Value::Qty(q) | Value::Fitted { size: q, .. } if q.base.is_finite() && (q.dims == Dims::LENGTH || q.dims.is_dimensionless()) => {
            Some(q.base)
        }
        Value::Int(n) => i64_to_f64(*n).ok(),
        Value::Rational { num, den } => rational_to_f64(*num, *den).ok(),
        _ => None,
    }
}
