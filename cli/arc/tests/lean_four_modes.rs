use arc_cli::{EXIT_FAIL, EXIT_OK, run_cli};
use arc_sys::fs::{Fs, MemFs};

fn args(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

const PURE_2D_PLATE: &str = r#"arcl 0.1.0

part Plate2D(width: Length = 100 mm, height: Length = 80 mm, thickness: Length = 8 mm) {
    w = width
    h = height
    t = thickness
}

part Hole2D(cx: Length = 0 mm, cy: Length = 0 mm, d: Length = 10 mm, show_dim: Bool = true) {
    x = cx
    y = cy
    dia = d
}

part Dim2D(x0: Length = 0 mm, y0: Length = 0 mm, x1: Length = 100 mm, y1: Length = 0 mm, offset: Length = 15 mm) {
    a = x0
    b = y0
}

part MountingPlate(width: Length = 160 mm, height: Length = 100 mm, edge: Length = 20 mm) {
    title = "Base Mounting Plate"
    document_id = "DWG-PLT-001"
    standard = "ISO"
    plate = Plate2D(width, height, 10 mm)
    hole_bl = Hole2D(edge, edge, 12 mm, true)
    hole_br = Hole2D(width - edge, edge, 12 mm, false)
    hole_tl = Hole2D(edge, height - edge, 12 mm, false)
    hole_tr = Hole2D(width - edge, height - edge, 12 mm, false)
    width_dim = Dim2D(0 mm, 0 mm, width, 0 mm, -16 mm)
    invariant width > 2 * edge, "plate wider than margins"
}
"#;

fn seat_gearbox(housing_width_mm: u32, shaft_span_mm: u32) -> String {
    format!(
        r#"arcl 0.1.0

pub part Housing(w: Length) {{
    width = w
    anchored_offset = 0 mm
    datums = Datums {{
        bore_left: -w / 2,
        bore_right: w / 2,
        face_left: -w / 2,
        face_right: w / 2
    }}
}}

pub part Shaft(span: Length) {{
    width = span
    anchored_offset = 0 mm
    datums = Datums {{
        shoulder_left: -span / 2,
        shoulder_right: span / 2
    }}
}}

pub part BearingLeft() {{
    width = 20 mm
    datums = Datums {{ outer_ring: 0 mm }}
    seat_spec = Seat {{
        kind: "in_bore_against_shoulder",
        bore_host: "housing",
        bore_datum: "bore_left",
        shoulder_host: "shaft",
        shoulder_datum: "shoulder_left",
        axial_clearance: 0 mm
    }}
}}

pub part BearingRight() {{
    width = 20 mm
    datums = Datums {{ outer_ring: 0 mm }}
    seat_spec = Seat {{
        kind: "in_bore_against_shoulder",
        bore_host: "housing",
        bore_datum: "bore_right",
        shoulder_host: "shaft",
        shoulder_datum: "shoulder_right",
        axial_clearance: 0 mm
    }}
}}

pub part Gearbox(housing_width: Length = {housing_width_mm} mm, shaft_span: Length = {shaft_span_mm} mm) {{
    let housing = Housing(housing_width)
    let shaft = Shaft(shaft_span)
    let bearing_left = BearingLeft()
    let bearing_right = BearingRight()
    let shaft_span_check = SpanCheck {{
        name: "shaft II",
        member_a: ["housing", "bore_left"],
        member_b: ["housing", "bore_right"],
        actual_span: shaft_span,
        tolerance: 0.001 mm
    }}
}}
"#
    )
}

fn parse_viewbox(svg: &str) -> Option<(f64, f64, f64, f64)> {
    let marker = "viewBox=\"";
    let start = svg.find(marker)?.saturating_add(marker.len());
    let rest = svg.get(start..)?;
    let end = rest.find('"')?;
    let mut vals = rest
        .get(..end)?
        .split_whitespace()
        .filter_map(|s| s.parse::<f64>().ok());
    Some((vals.next()?, vals.next()?, vals.next()?, vals.next()?))
}

#[test]
fn pure_2d_plate_builds_svg_without_3d_solid() {
    let mut fs = MemFs::new();
    fs.write_atomic("plate.arcl", PURE_2D_PLATE.as_bytes()).unwrap_or(());

    let out = run_cli(&args(&["build", "plate.arcl", "--emit", "svg", "-o", "out"]), &mut fs);
    assert_eq!(out.exit_code, EXIT_OK, "stderr: {}", out.stderr);

    let bytes = fs.read("out/plate.svg").unwrap_or_default();
    let svg = String::from_utf8(bytes).unwrap_or_default();
    assert!(svg.contains("<svg "));
    assert!(svg.contains("data-mode=\"2d\""));
    assert!(svg.contains("data-has-3d-solid=\"false\""));
    assert!(svg.contains("<line "));
    assert!(svg.contains("<circle "));
    assert!(svg.contains("data-entity=\"hole_tr\""));
    assert_eq!(parse_viewbox(&svg), Some((0.0, 0.0, 420.0, 297.0)));
}

#[test]
fn build_and_export_focus_produce_cropped_vector_svg() {
    let mut fs = MemFs::new();
    fs.write_atomic("plate.arcl", PURE_2D_PLATE.as_bytes()).unwrap_or(());

    let build_out = run_cli(
        &args(&["build", "plate.arcl", "--emit", "svg", "--focus", "hole_tr", "-o", "out"]),
        &mut fs,
    );
    assert_eq!(build_out.exit_code, EXIT_OK, "stderr: {}", build_out.stderr);
    let build_svg = String::from_utf8(fs.read("out/plate.svg").unwrap_or_default()).unwrap_or_default();
    assert!(build_svg.contains("width=\"1600\""));
    assert!(build_svg.contains("data-entity=\"hole_tr\""));
    let parsed_vb = parse_viewbox(&build_svg);
    assert!(parsed_vb.is_some(), "missing viewBox in cropped build SVG");
    let Some((_, _, bw, bh)) = parsed_vb else {
        return;
    };
    assert!(bw < 100.0 && bh < 100.0, "expected tightened viewBox, got w={bw} h={bh}");

    let export_out = run_cli(
        &args(&[
            "export",
            "plate.arcl",
            "--to",
            "svg",
            "--focus",
            "hole_tr",
            "--focus-width",
            "1200",
            "-o",
            "zoomed.svg",
        ]),
        &mut fs,
    );
    assert_eq!(export_out.exit_code, EXIT_OK, "stderr: {}", export_out.stderr);
    let export_svg = String::from_utf8(fs.read("zoomed.svg").unwrap_or_default()).unwrap_or_default();
    assert!(export_svg.contains("width=\"1200\""));
    let parsed_evb = parse_viewbox(&export_svg);
    assert!(parsed_evb.is_some(), "missing viewBox in cropped export SVG");
    let Some((_, _, ew, eh)) = parsed_evb else {
        return;
    };
    assert!((ew - bw).abs() < 1e-4 && (eh - bh).abs() < 1e-4);
}

#[test]
fn verify_checks_semantic_seat_span_pass_and_conflict() {
    let mut fs = MemFs::new();
    fs.write_atomic("gearbox_ok.arcl", seat_gearbox(260, 260).as_bytes()).unwrap_or(());
    fs.write_atomic("gearbox_bad.arcl", seat_gearbox(286, 260).as_bytes()).unwrap_or(());

    let ok_res = run_cli(&args(&["verify", "gearbox_ok.arcl"]), &mut fs);
    assert_eq!(ok_res.exit_code, EXIT_OK, "stdout: {} stderr: {}", ok_res.stdout, ok_res.stderr);
    assert!(ok_res.stdout.contains("seats:"), "{}", ok_res.stdout);
    assert!(ok_res.stdout.contains("pass=true"), "{}", ok_res.stdout);

    let bad_res = run_cli(&args(&["verify", "gearbox_bad.arcl"]), &mut fs);
    assert_eq!(bad_res.exit_code, EXIT_FAIL, "stdout: {} stderr: {}", bad_res.stdout, bad_res.stderr);
    assert!(bad_res.stdout.contains("SEAT_CONFLICT"), "{}", bad_res.stdout);
    assert!(
        bad_res.stdout.contains("shaft II is 26.0 mm too short for housing bore span"),
        "{}",
        bad_res.stdout
    );

    let bad_json = run_cli(&args(&["verify", "gearbox_bad.arcl", "--json"]), &mut fs);
    assert_eq!(bad_json.exit_code, EXIT_FAIL, "stdout: {}", bad_json.stdout);
    assert!(bad_json.stdout.contains("\"pass\":false"), "{}", bad_json.stdout);
    assert!(bad_json.stdout.contains("26.0 mm too short"), "{}", bad_json.stdout);
}

#[test]
fn help_keeps_zero_new_top_level_verbs() {
    let mut fs = MemFs::new();
    let short = run_cli(&args(&["--help"]), &mut fs);
    assert_eq!(short.exit_code, EXIT_OK);
    assert!(!short.stdout.contains("zoom"));

    let all = run_cli(&args(&["--help-all"]), &mut fs);
    assert_eq!(all.exit_code, EXIT_OK);
    assert!(!all.stdout.contains("  zoom "));
}
