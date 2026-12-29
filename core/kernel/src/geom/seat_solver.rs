use std::collections::{BTreeMap, VecDeque};

use crate::geom::GeomError;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DatumPlane {
    pub axis: [f64; 3],
    pub offset_m: f64,
}

impl DatumPlane {
    pub fn new(axis: [f64; 3], offset_m: f64) -> Result<Self, GeomError> {
        let [x, y, z] = axis;
        if !x.is_finite() || !y.is_finite() || !z.is_finite() || !offset_m.is_finite() {
            return Err(GeomError::NonFiniteValue);
        }
        let norm = x.hypot(y).hypot(z);
        if !norm.is_finite() || norm <= 1e-12 {
            return Err(GeomError::InvalidAxis);
        }
        Ok(Self { axis: [x / norm, y / norm, z / norm], offset_m })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct NamedDatum {
    pub part_id: String,
    pub datum_name: String,
    pub plane: DatumPlane,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SeatKind {
    InBoreAgainstShoulder {
        bore_host: String,
        bore_datum: String,
        shoulder_host: String,
        shoulder_datum: String,
        axial_clearance_m: f64,
    },
    FlushOnFace {
        host: String,
        face_datum: String,
        standoff_m: f64,
    },
    CenteredBetweenFaces {
        host_a: String,
        datum_a: String,
        host_b: String,
        datum_b: String,
    },
    ClampingRing {
        cover_host: String,
        cover_face: String,
        ring_host: String,
        ring_face: String,
        gasket_m: f64,
    },
    ThroughFlangeBolt {
        flange_host: String,
        seat_face: String,
        exit_face: String,
        bolt_shank_len_m: f64,
        nut_stack_m: f64,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct SeatPartSpec {
    pub part_id: String,
    pub width_along_axis_m: f64,
    pub datums_local: BTreeMap<String, f64>,
    pub seat: Option<SeatKind>,
    pub anchored_offset_m: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SpanCheckSpec {
    pub name: String,
    pub member_a: (String, String),
    pub member_b: (String, String),
    pub actual_span_m: f64,
    pub tolerance_m: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SeatConflict {
    pub check_name: String,
    pub required_m: f64,
    pub actual_m: f64,
    pub delta_m: f64,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SeatSolution {
    pub solved_offsets_m: BTreeMap<String, f64>,
    pub resolved_datums_m: BTreeMap<(String, String), f64>,
    pub conflicts: Vec<SeatConflict>,
    pub pass: bool,
}

fn geom_err(detail: &'static str) -> GeomError {
    GeomError::InvalidGeometry { detail }
}

fn require_non_neg(name: &'static str, value: f64) -> Result<(), GeomError> {
    require_finite(value)?;
    if value >= 0.0 {
        Ok(())
    } else {
        Err(GeomError::NegativeDimension { name, value })
    }
}

fn require_finite(value: f64) -> Result<(), GeomError> {
    if value.is_finite() { Ok(()) } else { Err(GeomError::NonFiniteValue) }
}

pub fn solve_seat_assembly(
    parts: &[SeatPartSpec],
    span_checks: &[SpanCheckSpec],
) -> Result<SeatSolution, GeomError> {
    let index_by_id = validate_and_index_parts(parts)?;
    let order = topo_sort_parts(parts, &index_by_id)?;
    let mut solved_offsets_m = BTreeMap::new();
    let mut resolved_datums_m = BTreeMap::new();
    let mut conflicts = Vec::new();

    for idx in order {
        let part = parts.get(idx).ok_or_else(|| geom_err("topological index out of range"))?;
        let offset_m = resolve_part_offset(part, &resolved_datums_m, &mut conflicts)?;
        require_finite(offset_m)?;
        let _ = solved_offsets_m.insert(part.part_id.clone(), offset_m);
        for (datum_name, local_offset_m) in &part.datums_local {
            let world_offset_m = offset_m + *local_offset_m;
            require_finite(world_offset_m)?;
            let _ = resolved_datums_m.insert((part.part_id.clone(), datum_name.clone()), world_offset_m);
        }
    }

    evaluate_span_checks(span_checks, &resolved_datums_m, &mut conflicts)?;
    let pass = conflicts.is_empty();
    Ok(SeatSolution { solved_offsets_m, resolved_datums_m, conflicts, pass })
}

fn validate_and_index_parts(parts: &[SeatPartSpec]) -> Result<BTreeMap<&str, usize>, GeomError> {
    let mut index_by_id = BTreeMap::new();
    for (idx, part) in parts.iter().enumerate() {
        if part.part_id.trim().is_empty() {
            return Err(GeomError::EmptyTopoField { field: "part_id" });
        }
        require_non_neg("width_along_axis_m", part.width_along_axis_m)?;
        for (datum_name, local_offset_m) in &part.datums_local {
            if datum_name.trim().is_empty() {
                return Err(GeomError::EmptyTopoField { field: "datum_name" });
            }
            require_finite(*local_offset_m)?;
        }
        match (part.anchored_offset_m, &part.seat) {
            (Some(anchor), None) => require_finite(anchor)?,
            (None, Some(seat)) => validate_seat_values(seat)?,
            (Some(_), Some(_)) => return Err(geom_err("seat part cannot be both anchored and seated")),
            (None, None) => return Err(geom_err("seat part must be anchored or have a seat constraint")),
        }
        if index_by_id.insert(part.part_id.as_str(), idx).is_some() {
            return Err(geom_err("duplicate seat part id"));
        }
    }
    Ok(index_by_id)
}

fn validate_seat_values(seat: &SeatKind) -> Result<(), GeomError> {
    match seat {
        SeatKind::InBoreAgainstShoulder { axial_clearance_m, .. } => require_finite(*axial_clearance_m),
        SeatKind::FlushOnFace { standoff_m, .. } => require_finite(*standoff_m),
        SeatKind::CenteredBetweenFaces { .. } => Ok(()),
        SeatKind::ClampingRing { gasket_m, .. } => require_finite(*gasket_m),
        SeatKind::ThroughFlangeBolt { bolt_shank_len_m, nut_stack_m, .. } => {
            require_non_neg("bolt_shank_len_m", *bolt_shank_len_m)?;
            require_non_neg("nut_stack_m", *nut_stack_m)
        }
    }
}

fn seat_dependencies(seat: &SeatKind) -> Vec<(&str, &str)> {
    match seat {
        SeatKind::InBoreAgainstShoulder { bore_host, bore_datum, shoulder_host, shoulder_datum, .. } => {
            vec![(bore_host.as_str(), bore_datum.as_str()), (shoulder_host.as_str(), shoulder_datum.as_str())]
        }
        SeatKind::FlushOnFace { host, face_datum, .. } => vec![(host.as_str(), face_datum.as_str())],
        SeatKind::CenteredBetweenFaces { host_a, datum_a, host_b, datum_b } => {
            vec![(host_a.as_str(), datum_a.as_str()), (host_b.as_str(), datum_b.as_str())]
        }
        SeatKind::ClampingRing { cover_host, cover_face, ring_host, ring_face, .. } => {
            vec![(cover_host.as_str(), cover_face.as_str()), (ring_host.as_str(), ring_face.as_str())]
        }
        SeatKind::ThroughFlangeBolt { flange_host, seat_face, exit_face, .. } => {
            vec![(flange_host.as_str(), seat_face.as_str()), (flange_host.as_str(), exit_face.as_str())]
        }
    }
}

fn topo_sort_parts(
    parts: &[SeatPartSpec],
    index_by_id: &BTreeMap<&str, usize>,
) -> Result<Vec<usize>, GeomError> {
    let count = parts.len();
    let mut indegree = vec![0usize; count];
    let mut dependents: Vec<Vec<usize>> = vec![Vec::new(); count];

    for (idx, part) in parts.iter().enumerate() {
        let Some(seat) = &part.seat else { continue };
        let mut seen_deps = Vec::new();
        for (host, datum) in seat_dependencies(seat) {
            let dep_idx = *index_by_id.get(host).ok_or_else(|| geom_err("seat references unknown host part"))?;
            let dep_part = parts.get(dep_idx).ok_or_else(|| geom_err("dependency index out of range"))?;
            if !dep_part.datums_local.contains_key(datum) {
                return Err(geom_err("seat references unknown datum"));
            }
            if dep_idx == idx {
                return Err(geom_err("cyclic seating constraint dependency"));
            }
            if !seen_deps.contains(&dep_idx) {
                seen_deps.push(dep_idx);
                if let Some(deg) = indegree.get_mut(idx) {
                    *deg = deg.checked_add(1).ok_or(GeomError::IndexOverflow)?;
                }
                if let Some(list) = dependents.get_mut(dep_idx) {
                    list.push(idx);
                }
            }
        }
    }

    let mut queue = VecDeque::new();
    for (idx, deg) in indegree.iter().enumerate() {
        if *deg == 0 {
            queue.push_back(idx);
        }
    }

    let mut order = Vec::with_capacity(count);
    while let Some(curr) = queue.pop_front() {
        order.push(curr);
        if let Some(next_list) = dependents.get(curr) {
            for &next in next_list {
                if let Some(deg) = indegree.get_mut(next) {
                    *deg = deg.saturating_sub(1);
                    if *deg == 0 {
                        queue.push_back(next);
                    }
                }
            }
        }
    }

    if order.len() != count {
        return Err(geom_err("cyclic seating constraint dependency"));
    }
    Ok(order)
}

fn lookup_datum(
    resolved_datums_m: &BTreeMap<(String, String), f64>,
    host: &str,
    datum: &str,
) -> Result<f64, GeomError> {
    resolved_datums_m
        .get(&(host.to_owned(), datum.to_owned()))
        .copied()
        .ok_or_else(|| geom_err("seat references unresolved datum"))
}

fn resolve_part_offset(
    part: &SeatPartSpec,
    resolved_datums_m: &BTreeMap<(String, String), f64>,
    conflicts: &mut Vec<SeatConflict>,
) -> Result<f64, GeomError> {
    if let Some(anchor) = part.anchored_offset_m {
        return Ok(anchor);
    }
    let seat = part.seat.as_ref().ok_or_else(|| geom_err("seat part missing constraint"))?;
    match seat {
        SeatKind::InBoreAgainstShoulder { bore_host, bore_datum, shoulder_host, shoulder_datum, axial_clearance_m } => {
            let bore_pos = lookup_datum(resolved_datums_m, bore_host, bore_datum)?;
            let _ = lookup_datum(resolved_datums_m, shoulder_host, shoulder_datum)?;
            Ok(bore_pos + *axial_clearance_m)
        }
        SeatKind::FlushOnFace { host, face_datum, standoff_m } => {
            Ok(lookup_datum(resolved_datums_m, host, face_datum)? + *standoff_m)
        }
        SeatKind::CenteredBetweenFaces { host_a, datum_a, host_b, datum_b } => {
            let pos_a = lookup_datum(resolved_datums_m, host_a, datum_a)?;
            let pos_b = lookup_datum(resolved_datums_m, host_b, datum_b)?;
            Ok(0.5 * (pos_a + pos_b))
        }
        SeatKind::ClampingRing { cover_host, cover_face, ring_host, ring_face, gasket_m } => {
            let _ = lookup_datum(resolved_datums_m, cover_host, cover_face)?;
            Ok(lookup_datum(resolved_datums_m, ring_host, ring_face)? + *gasket_m)
        }
        SeatKind::ThroughFlangeBolt { flange_host, seat_face, exit_face, bolt_shank_len_m, nut_stack_m } => {
            let seat_pos = lookup_datum(resolved_datums_m, flange_host, seat_face)?;
            let exit_pos = lookup_datum(resolved_datums_m, flange_host, exit_face)?;
            let required_grip_m = (exit_pos - seat_pos).abs() + *nut_stack_m;
            let delta_m = *bolt_shank_len_m - required_grip_m;
            if delta_m < -1e-9 {
                conflicts.push(SeatConflict {
                    check_name: format!("{} bolt grip", part.part_id),
                    required_m: required_grip_m,
                    actual_m: *bolt_shank_len_m,
                    delta_m,
                    message: format!(
                        "bolt {} is {:.1} mm too short for flange grip + nut stack (required {:.1} mm, actual {:.1} mm)",
                        part.part_id, (-delta_m) * 1000.0, required_grip_m * 1000.0, *bolt_shank_len_m * 1000.0
                    ),
                });
            }
            Ok(seat_pos)
        }
    }
}

fn evaluate_span_checks(
    span_checks: &[SpanCheckSpec],
    resolved_datums_m: &BTreeMap<(String, String), f64>,
    conflicts: &mut Vec<SeatConflict>,
) -> Result<(), GeomError> {
    for check in span_checks {
        if check.name.trim().is_empty() {
            return Err(GeomError::EmptyTopoField { field: "span_check.name" });
        }
        require_non_neg("actual_span_m", check.actual_span_m)?;
        require_non_neg("tolerance_m", check.tolerance_m)?;
        let pos_a = lookup_datum(resolved_datums_m, &check.member_a.0, &check.member_a.1)?;
        let pos_b = lookup_datum(resolved_datums_m, &check.member_b.0, &check.member_b.1)?;
        let required_m = (pos_b - pos_a).abs();
        let actual_m = check.actual_span_m;
        let delta_m = actual_m - required_m;
        if delta_m.abs() > check.tolerance_m {
            let relation = if delta_m < 0.0 { "too short" } else { "too long" };
            conflicts.push(SeatConflict {
                check_name: check.name.clone(),
                required_m,
                actual_m,
                delta_m,
                message: format!(
                    "{} is {:.1} mm {} for housing bore span (required {:.1} mm, actual {:.1} mm)",
                    check.name, delta_m.abs() * 1000.0, relation, required_m * 1000.0, actual_m * 1000.0
                ),
            });
        }
    }
    Ok(())
}
