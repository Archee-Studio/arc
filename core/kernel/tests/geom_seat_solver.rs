use std::collections::BTreeMap;

use arc_kernel::geom::seat_solver::{
    DatumPlane, NamedDatum, SeatKind, SeatPartSpec, SeatSolution, SpanCheckSpec,
    solve_seat_assembly,
};
use arc_kernel::geom::GeomError;

fn datums(entries: &[(&str, f64)]) -> BTreeMap<String, f64> {
    let mut map = BTreeMap::new();
    for &(k, v) in entries {
        let _ = map.insert(k.to_owned(), v);
    }
    map
}

fn approx(a: f64, b: f64, eps: f64) -> bool {
    (a - b).abs() <= eps
}

fn ensure(cond: bool, msg: &str) -> Result<(), String> {
    if cond { Ok(()) } else { Err(msg.to_owned()) }
}

fn build_gearbox_assembly(housing_w: f64, shaft_span: f64, bolt_shank_len: f64) -> (Vec<SeatPartSpec>, Vec<SpanCheckSpec>) {
    let hw = housing_w * 0.5;
    let ss = shaft_span * 0.5;

    let parts = vec![
        SeatPartSpec {
            part_id: "housing".to_owned(),
            width_along_axis_m: housing_w,
            datums_local: datums(&[
                ("bore_left", -hw),
                ("bore_right", hw),
                ("face_left", -hw),
                ("face_right", hw),
            ]),
            seat: None,
            anchored_offset_m: Some(0.0),
        },
        SeatPartSpec {
            part_id: "shaft_II".to_owned(),
            width_along_axis_m: shaft_span,
            datums_local: datums(&[("shoulder_left", -ss), ("shoulder_right", ss)]),
            seat: None,
            anchored_offset_m: Some(0.0),
        },
        SeatPartSpec {
            part_id: "bearing_left".to_owned(),
            width_along_axis_m: 0.020,
            datums_local: datums(&[("outer_ring", 0.0), ("inner_face", 0.010)]),
            seat: Some(SeatKind::InBoreAgainstShoulder {
                bore_host: "housing".to_owned(),
                bore_datum: "bore_left".to_owned(),
                shoulder_host: "shaft_II".to_owned(),
                shoulder_datum: "shoulder_left".to_owned(),
                axial_clearance_m: 0.0,
            }),
            anchored_offset_m: None,
        },
        SeatPartSpec {
            part_id: "bearing_right".to_owned(),
            width_along_axis_m: 0.020,
            datums_local: datums(&[("outer_ring", 0.0), ("inner_face", -0.010)]),
            seat: Some(SeatKind::InBoreAgainstShoulder {
                bore_host: "housing".to_owned(),
                bore_datum: "bore_right".to_owned(),
                shoulder_host: "shaft_II".to_owned(),
                shoulder_datum: "shoulder_right".to_owned(),
                axial_clearance_m: 0.0,
            }),
            anchored_offset_m: None,
        },
        SeatPartSpec {
            part_id: "cover_left".to_owned(),
            width_along_axis_m: 0.018,
            datums_local: datums(&[("seat_face", -0.018), ("exit_face", 0.0)]),
            seat: Some(SeatKind::FlushOnFace {
                host: "housing".to_owned(),
                face_datum: "face_left".to_owned(),
                standoff_m: 0.0,
            }),
            anchored_offset_m: None,
        },
        SeatPartSpec {
            part_id: "cover_right".to_owned(),
            width_along_axis_m: 0.018,
            datums_local: datums(&[("seat_face", 0.018), ("exit_face", 0.0)]),
            seat: Some(SeatKind::FlushOnFace {
                host: "housing".to_owned(),
                face_datum: "face_right".to_owned(),
                standoff_m: 0.0,
            }),
            anchored_offset_m: None,
        },
        SeatPartSpec {
            part_id: "seal_right".to_owned(),
            width_along_axis_m: 0.008,
            datums_local: datums(&[("lip", 0.004)]),
            seat: Some(SeatKind::ClampingRing {
                cover_host: "cover_right".to_owned(),
                cover_face: "exit_face".to_owned(),
                ring_host: "bearing_right".to_owned(),
                ring_face: "outer_ring".to_owned(),
                gasket_m: 0.001,
            }),
            anchored_offset_m: None,
        },
        SeatPartSpec {
            part_id: "gear_center".to_owned(),
            width_along_axis_m: 0.040,
            datums_local: datums(&[("center", 0.0)]),
            seat: Some(SeatKind::CenteredBetweenFaces {
                host_a: "bearing_left".to_owned(),
                datum_a: "outer_ring".to_owned(),
                host_b: "bearing_right".to_owned(),
                datum_b: "outer_ring".to_owned(),
            }),
            anchored_offset_m: None,
        },
        SeatPartSpec {
            part_id: "bolt_left".to_owned(),
            width_along_axis_m: bolt_shank_len,
            datums_local: datums(&[("under_head", 0.0)]),
            seat: Some(SeatKind::ThroughFlangeBolt {
                flange_host: "cover_left".to_owned(),
                seat_face: "seat_face".to_owned(),
                exit_face: "exit_face".to_owned(),
                bolt_shank_len_m: bolt_shank_len,
                nut_stack_m: 0.012,
            }),
            anchored_offset_m: None,
        },
        SeatPartSpec {
            part_id: "bolt_right".to_owned(),
            width_along_axis_m: bolt_shank_len,
            datums_local: datums(&[("under_head", 0.0)]),
            seat: Some(SeatKind::ThroughFlangeBolt {
                flange_host: "cover_right".to_owned(),
                seat_face: "seat_face".to_owned(),
                exit_face: "exit_face".to_owned(),
                bolt_shank_len_m: bolt_shank_len,
                nut_stack_m: 0.012,
            }),
            anchored_offset_m: None,
        },
    ];

    let checks = vec![SpanCheckSpec {
        name: "shaft II".to_owned(),
        member_a: ("housing".to_owned(), "bore_left".to_owned()),
        member_b: ("housing".to_owned(), "bore_right".to_owned()),
        actual_span_m: shaft_span,
        tolerance_m: 1e-6,
    }];

    (parts, checks)
}

fn get_offset(sol: &SeatSolution, id: &str) -> Result<f64, String> {
    sol.solved_offsets_m
        .get(id)
        .copied()
        .ok_or_else(|| format!("missing solved offset for {id}"))
}

#[test]
fn nominal_housing_260mm_solves_flush() -> Result<(), String> {
    let (parts, checks) = build_gearbox_assembly(0.260, 0.260, 0.035);
    let sol = solve_seat_assembly(&parts, &checks).map_err(|e| e.to_string())?;

    ensure(sol.pass, &format!("expected pass, got conflicts: {:?}", sol.conflicts))?;
    ensure(sol.conflicts.is_empty(), "expected no conflicts")?;
    ensure(approx(get_offset(&sol, "bearing_left")?, -0.130, 1e-12), "bearing_left")?;
    ensure(approx(get_offset(&sol, "bearing_right")?, 0.130, 1e-12), "bearing_right")?;
    ensure(approx(get_offset(&sol, "cover_left")?, -0.130, 1e-12), "cover_left")?;
    ensure(approx(get_offset(&sol, "cover_right")?, 0.130, 1e-12), "cover_right")?;
    ensure(approx(get_offset(&sol, "seal_right")?, 0.131, 1e-12), "seal_right")?;
    ensure(approx(get_offset(&sol, "gear_center")?, 0.0, 1e-12), "gear_center")?;
    ensure(approx(get_offset(&sol, "bolt_left")?, -0.148, 1e-12), "bolt_left")?;
    ensure(approx(get_offset(&sol, "bolt_right")?, 0.148, 1e-12), "bolt_right")?;

    let bore_left = sol
        .resolved_datums_m
        .get(&("housing".to_owned(), "bore_left".to_owned()))
        .copied()
        .ok_or("missing housing.bore_left")?;
    let cover_left_exit = sol
        .resolved_datums_m
        .get(&("cover_left".to_owned(), "exit_face".to_owned()))
        .copied()
        .ok_or("missing cover_left.exit_face")?;
    ensure(approx(bore_left, cover_left_exit, 1e-12), "cover must sit flush on bore face")?;
    Ok(())
}

#[test]
fn widened_housing_without_widened_shaft_reports_26mm_shortfall() -> Result<(), String> {
    let (parts, checks) = build_gearbox_assembly(0.286, 0.260, 0.035);
    let sol = solve_seat_assembly(&parts, &checks).map_err(|e| e.to_string())?;

    ensure(!sol.pass, "expected failure when shaft is unlinked")?;
    ensure(sol.conflicts.len() == 1, "expected exactly 1 conflict")?;
    let conflict = sol.conflicts.first().ok_or("missing conflict")?;
    ensure(conflict.check_name == "shaft II", "unexpected check_name")?;
    ensure(approx(conflict.required_m, 0.286, 1e-12), "required_m")?;
    ensure(approx(conflict.actual_m, 0.260, 1e-12), "actual_m")?;
    ensure(approx(conflict.delta_m, -0.026, 1e-12), "delta_m")?;
    ensure(
        conflict.message
            == "shaft II is 26.0 mm too short for housing bore span (required 286.0 mm, actual 260.0 mm)",
        &format!("unexpected message: {}", conflict.message),
    )?;
    Ok(())
}

#[test]
fn widened_housing_with_linked_shaft_shifts_all_parts_by_13mm() -> Result<(), String> {
    let (nom_parts, nom_checks) = build_gearbox_assembly(0.260, 0.260, 0.035);
    let (wide_parts, wide_checks) = build_gearbox_assembly(0.286, 0.286, 0.035);
    let nom = solve_seat_assembly(&nom_parts, &nom_checks).map_err(|e| e.to_string())?;
    let wide = solve_seat_assembly(&wide_parts, &wide_checks).map_err(|e| e.to_string())?;

    ensure(nom.pass, "nominal must pass")?;
    ensure(wide.pass, "widened linked must pass")?;
    ensure(wide.conflicts.is_empty(), "widened linked must have no conflicts")?;

    for left_id in ["bearing_left", "cover_left", "bolt_left"] {
        let shift = get_offset(&wide, left_id)? - get_offset(&nom, left_id)?;
        ensure(approx(shift, -0.013, 1e-12), &format!("{left_id} shifted by {shift}"))?;
    }
    for right_id in ["bearing_right", "cover_right", "seal_right", "bolt_right"] {
        let shift = get_offset(&wide, right_id)? - get_offset(&nom, right_id)?;
        ensure(approx(shift, 0.013, 1e-12), &format!("{right_id} shifted by {shift}"))?;
    }
    ensure(approx(get_offset(&wide, "gear_center")?, 0.0, 1e-12), "gear_center")?;
    Ok(())
}

#[test]
fn shaft_too_long_reports_too_long_message() -> Result<(), String> {
    let (parts, checks) = build_gearbox_assembly(0.260, 0.275, 0.035);
    let sol = solve_seat_assembly(&parts, &checks).map_err(|e| e.to_string())?;

    ensure(!sol.pass, "expected failure")?;
    let conflict = sol.conflicts.first().ok_or("missing conflict")?;
    ensure(conflict.delta_m > 0.0, "expected positive delta")?;
    ensure(
        conflict.message
            == "shaft II is 15.0 mm too long for housing bore span (required 260.0 mm, actual 275.0 mm)",
        &format!("unexpected message: {}", conflict.message),
    )?;
    Ok(())
}

#[test]
fn short_bolt_fails_grip_check() -> Result<(), String> {
    let (parts, checks) = build_gearbox_assembly(0.260, 0.260, 0.025);
    let sol = solve_seat_assembly(&parts, &checks).map_err(|e| e.to_string())?;

    ensure(!sol.pass, "expected bolt grip failure")?;
    ensure(sol.conflicts.len() == 2, "expected 2 bolt conflicts")?;
    let first = sol.conflicts.first().ok_or("missing bolt conflict")?;
    ensure(
        first.message.contains("too short for flange grip + nut stack"),
        &format!("unexpected message: {}", first.message),
    )?;
    ensure(approx(first.required_m, 0.030, 1e-12), "required_m")?;
    ensure(approx(first.actual_m, 0.025, 1e-12), "actual_m")?;
    Ok(())
}

#[test]
fn cyclic_seat_graph_returns_error() {
    let parts = vec![
        SeatPartSpec {
            part_id: "part_a".to_owned(),
            width_along_axis_m: 0.010,
            datums_local: datums(&[("face", 0.0)]),
            seat: Some(SeatKind::FlushOnFace {
                host: "part_b".to_owned(),
                face_datum: "face".to_owned(),
                standoff_m: 0.0,
            }),
            anchored_offset_m: None,
        },
        SeatPartSpec {
            part_id: "part_b".to_owned(),
            width_along_axis_m: 0.010,
            datums_local: datums(&[("face", 0.0)]),
            seat: Some(SeatKind::FlushOnFace {
                host: "part_a".to_owned(),
                face_datum: "face".to_owned(),
                standoff_m: 0.0,
            }),
            anchored_offset_m: None,
        },
    ];
    let res = solve_seat_assembly(&parts, &[]);
    assert!(matches!(res, Err(GeomError::InvalidGeometry { .. })));
}

#[test]
fn datum_plane_and_named_datum_validate_axis() -> Result<(), String> {
    let plane = DatumPlane::new([0.0, 2.0, 0.0], 0.130).map_err(|e| e.to_string())?;
    ensure(approx(plane.axis[1], 1.0, 1e-12), "normalized axis y")?;
    ensure(approx(plane.offset_m, 0.130, 1e-12), "offset_m")?;

    let named = NamedDatum {
        part_id: "housing".to_owned(),
        datum_name: "bore_right".to_owned(),
        plane,
    };
    ensure(named.part_id == "housing", "part_id")?;
    ensure(named.datum_name == "bore_right", "datum_name")?;
    ensure(
        matches!(
            DatumPlane::new([0.0, 0.0, 0.0], 0.0),
            Err(GeomError::InvalidAxis)
        ),
        "zero axis must fail",
    )?;
    let huge = DatumPlane::new([1.0e200, 0.0, 0.0], 0.0).map_err(|e| e.to_string())?;
    ensure(approx(huge.axis[0], 1.0, 1e-12), "huge finite axis must normalize cleanly")?;
    ensure(huge.axis[0].is_finite(), "huge finite axis must stay finite")?;

    let nan_width = vec![SeatPartSpec {
        part_id: "bad_w".to_owned(),
        width_along_axis_m: f64::NAN,
        datums_local: BTreeMap::new(),
        seat: None,
        anchored_offset_m: Some(0.0),
    }];
    ensure(
        matches!(solve_seat_assembly(&nan_width, &[]), Err(GeomError::NonFiniteValue)),
        "NaN width must return NonFiniteValue",
    )?;
    Ok(())
}
