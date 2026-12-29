use arc_compiler::eval::seat_lower::lower_and_solve_seats;
use arc_compiler::eval::{EvalConfig, Value, eval_part_source};
use arc_kernel::units::{Dims, Quantity};

const GEARBOX_ARCL: &str = r#"arcl 0.1.0

pub part Housing(w: Length) {
    width = w
    anchored_offset = 0 mm
    datums = Datums {
        bore_left: -w / 2,
        bore_right: w / 2,
        face_left: -w / 2,
        face_right: w / 2
    }
}

pub part Shaft(span: Length) {
    width = span
    anchored_offset = 0 mm
    datums = Datums {
        shoulder_left: -span / 2,
        shoulder_right: span / 2
    }
}

pub part BearingLeft() {
    width = 20 mm
    datums = Datums { outer_ring: 0 mm }
    seat_spec = Seat {
        kind: "in_bore_against_shoulder",
        bore_host: "housing",
        bore_datum: "bore_left",
        shoulder_host: "shaft",
        shoulder_datum: "shoulder_left",
        axial_clearance: 0 mm
    }
}

pub part BearingRight() {
    width = 20 mm
    datums = Datums { outer_ring: 0 mm }
    seat_spec = Seat {
        kind: "in_bore_against_shoulder",
        bore_host: "housing",
        bore_datum: "bore_right",
        shoulder_host: "shaft",
        shoulder_datum: "shoulder_right",
        axial_clearance: 0 mm
    }
}

pub part CoverLeft() {
    width = 18 mm
    datums = Datums {
        seat_face: -18 mm,
        exit_face: 0 mm
    }
    seat_spec = Seat {
        kind: "flush_on_face",
        host: "housing",
        face_datum: "face_left",
        standoff: 0 mm
    }
}

pub part CoverRight() {
    width = 18 mm
    datums = Datums {
        seat_face: 18 mm,
        exit_face: 0 mm
    }
    seat_spec = Seat {
        kind: "flush_on_face",
        host: "housing",
        face_datum: "face_right",
        standoff: 0 mm
    }
}

pub part BoltLeft() {
    width = 35 mm
    seat_spec = Seat {
        kind: "through_flange_bolt",
        flange_host: "cover_left",
        seat_face: "seat_face",
        exit_face: "exit_face",
        bolt_shank_len: 35 mm,
        nut_stack: 12 mm
    }
}

pub part BoltRight() {
    width = 35 mm
    seat_spec = Seat {
        kind: "through_flange_bolt",
        flange_host: "cover_right",
        seat_face: "seat_face",
        exit_face: "exit_face",
        bolt_shank_len: 35 mm,
        nut_stack: 12 mm
    }
}

pub part Gearbox(housing_width: Length, shaft_span: Length) {
    let housing = Housing(housing_width)
    let shaft = Shaft(shaft_span)
    let bearing_left = BearingLeft()
    let bearing_right = BearingRight()
    let cover_left = CoverLeft()
    let cover_right = CoverRight()
    let bolt_left = BoltLeft()
    let bolt_right = BoltRight()
    let shaft_span_check = SpanCheck {
        name: "shaft II",
        member_a: ["housing", "bore_left"],
        member_b: ["housing", "bore_right"],
        actual_span: shaft_span,
        tolerance: 0.001 mm
    }
}
"#;

fn approx(a: f64, b: f64, eps: f64) -> bool {
    (a - b).abs() <= eps
}

fn ensure(cond: bool, msg: &str) -> Result<(), String> {
    if cond { Ok(()) } else { Err(msg.to_owned()) }
}

fn len_mm(mm: f64) -> Result<Value, String> {
    Quantity::new(mm * 0.001, Dims::LENGTH, false)
        .map(Value::Qty)
        .map_err(|e| e.to_string())
}

fn offset_of(sol: &arc_kernel::geom::seat_solver::SeatSolution, id: &str) -> Result<f64, String> {
    sol.solved_offsets_m
        .get(id)
        .copied()
        .ok_or_else(|| format!("missing solved offset for {id}"))
}

#[test]
fn arcl_gearbox_nominal_and_widened_housing_lower_and_solve() -> Result<(), String> {
    let cfg = EvalConfig::default();

    let nom_root = eval_part_source(
        GEARBOX_ARCL,
        "Gearbox",
        &[len_mm(260.0)?, len_mm(260.0)?],
        &cfg,
    )
        .map_err(|e| e.to_string())?;
    let nom = lower_and_solve_seats(&nom_root).map_err(|e| e.to_string())?;
    ensure(nom.pass, &format!("expected nominal pass, got {:?}", nom.conflicts))?;
    ensure(approx(offset_of(&nom, "bearing_left")?, -0.130, 1e-12), "bearing_left")?;
    ensure(approx(offset_of(&nom, "bearing_right")?, 0.130, 1e-12), "bearing_right")?;
    ensure(approx(offset_of(&nom, "cover_left")?, -0.130, 1e-12), "cover_left")?;
    ensure(approx(offset_of(&nom, "cover_right")?, 0.130, 1e-12), "cover_right")?;
    ensure(approx(offset_of(&nom, "bolt_left")?, -0.148, 1e-12), "bolt_left")?;
    ensure(approx(offset_of(&nom, "bolt_right")?, 0.148, 1e-12), "bolt_right")?;

    let bad_root = eval_part_source(
        GEARBOX_ARCL,
        "Gearbox",
        &[len_mm(286.0)?, len_mm(260.0)?],
        &cfg,
    )
    .map_err(|e| e.to_string())?;
    let bad = lower_and_solve_seats(&bad_root).map_err(|e| e.to_string())?;
    ensure(!bad.pass, "expected shortfall failure")?;
    ensure(bad.conflicts.len() == 1, "expected 1 conflict")?;
    let conflict = bad.conflicts.first().ok_or("missing conflict")?;
    ensure(
        conflict.message
            == "shaft II is 26.0 mm too short for housing bore span (required 286.0 mm, actual 260.0 mm)",
        &format!("unexpected message: {}", conflict.message),
    )?;

    let wide_root = eval_part_source(
        GEARBOX_ARCL,
        "Gearbox",
        &[len_mm(286.0)?, len_mm(286.0)?],
        &cfg,
    )
    .map_err(|e| e.to_string())?;
    let wide = lower_and_solve_seats(&wide_root).map_err(|e| e.to_string())?;
    ensure(wide.pass, &format!("expected widened linked pass, got {:?}", wide.conflicts))?;
    ensure(
        approx(
            offset_of(&wide, "bearing_left")? - offset_of(&nom, "bearing_left")?,
            -0.013,
            1e-12,
        ),
        "bearing_left shift",
    )?;
    ensure(
        approx(
            offset_of(&wide, "bearing_right")? - offset_of(&nom, "bearing_right")?,
            0.013,
            1e-12,
        ),
        "bearing_right shift",
    )?;
    ensure(
        approx(
            offset_of(&wide, "cover_right")? - offset_of(&nom, "cover_right")?,
            0.013,
            1e-12,
        ),
        "cover_right shift",
    )?;
    ensure(
        approx(
            offset_of(&wide, "bolt_right")? - offset_of(&nom, "bolt_right")?,
            0.013,
            1e-12,
        ),
        "bolt_right shift",
    )?;
    Ok(())
}

#[test]
fn arcl_clamping_ring_and_flat_span_check_fields_lower_cleanly() -> Result<(), String> {
    let src = r#"arcl 0.1.0

pub part Housing() {
    anchored_offset = 0 mm
    datums = Datums {
        left: -130 mm,
        right: 130 mm
    }
}

pub part Bearing() {
    datums = Datums { outer_ring: 0 mm }
    seat_spec = Seat {
        kind: "flush_on_face",
        host: "housing",
        face_datum: "right"
    }
}

pub part Seal() {
    seat_spec = Seat {
        kind: "clamping_ring",
        cover_host: "housing",
        cover_face: "right",
        ring_host: "bearing",
        ring_face: "outer_ring",
        gasket: 2 mm
    }
}

pub part Spacer() {
    seat_spec = Seat {
        kind: "centered_between_faces",
        host_a: "housing",
        datum_a: "left",
        host_b: "housing",
        datum_b: "right"
    }
}

pub part Root() {
    let housing = Housing()
    let bearing = Bearing()
    let seal = Seal()
    let spacer = Spacer()
    let span_checks = [
        SpanCheck {
            name: "shaft II",
            member_a_host: "housing",
            member_a_datum: "left",
            member_b_host: "housing",
            member_b_datum: "right",
            actual_span: 260 mm,
            tolerance: 0.01 mm
        }
    ]
}
"#;
    let cfg = EvalConfig::default();
    let root = eval_part_source(src, "Root", &[], &cfg).map_err(|e| e.to_string())?;
    let sol = lower_and_solve_seats(&root).map_err(|e| e.to_string())?;
    ensure(sol.pass, "expected pass")?;
    ensure(approx(offset_of(&sol, "bearing")?, 0.130, 1e-12), "bearing")?;
    ensure(approx(offset_of(&sol, "seal")?, 0.132, 1e-12), "seal")?;
    ensure(approx(offset_of(&sol, "spacer")?, 0.0, 1e-12), "spacer")?;
    Ok(())
}

#[test]
fn arcl_cyclic_seat_returns_error() -> Result<(), String> {
    let src = r#"arcl 0.1.0

pub part PartA() {
    datums = Datums { f: 0 mm }
    seat_spec = Seat {
        kind: "flush_on_face",
        host: "part_b",
        face_datum: "f"
    }
}

pub part PartB() {
    datums = Datums { f: 0 mm }
    seat_spec = Seat {
        kind: "flush_on_face",
        host: "part_a",
        face_datum: "f"
    }
}

pub part Cycle() {
    let part_a = PartA()
    let part_b = PartB()
}
"#;
    let cfg = EvalConfig::default();
    let root = eval_part_source(src, "Cycle", &[], &cfg).map_err(|e| e.to_string())?;
    ensure(lower_and_solve_seats(&root).is_err(), "expected cycle error")?;
    Ok(())
}
