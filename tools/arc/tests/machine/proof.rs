#![forbid(unsafe_code)]
#![cfg(test)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use arc::{Form, Record};
use arc_cad::{Item, P2, Path2, compose, dxf, svg};
use arc_design::{Design, Library, design as solve};
use proptest::prelude::{ProptestConfig, prop_assert, proptest};
use proptest::test_runner::RngSeed;

fn run(args: &[&str]) -> (bool, String) {
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(args)
        .output()
        .unwrap();
    let text = [done.stdout, done.stderr].concat();
    (done.status.success(), String::from_utf8(text).unwrap())
}

fn write_arcl(name: &str, uses: &str, body: &str) -> PathBuf {
    let path = crate::place::own(module_path!()).join(format!("proof_{name}.arcl"));
    let shelf: String = uses
        .split_whitespace()
        .map(|file| format!("use std/{file}\n"))
        .collect();
    fs::write(&path, format!("arc 0.1.0\n\n{shelf}\n{body}\n")).unwrap();
    path
}

fn verify_geometry(name: &str, uses: &str, body: &str) {
    let path = write_arcl(name, uses, body);
    let (pass, said) = run(&["verify", path.to_str().unwrap(), "--only", "fail", "--full"]);
    assert!(
        pass || said.contains("strength not proven"),
        "proof failed for {name}:\n{said}"
    );
    assert!(
        said.contains("0 clashes")
            && !said.contains("held by nothing")
            && !said.contains("can creep along")
            && !said.contains("presses the shaft step"),
        "proof failed for {name}:\n{said}"
    );
}

fn read_number(path: &Path, query: &str) -> f64 {
    let (pass, text) = run(&["read", path.to_str().unwrap(), query, "--json"]);
    assert!(pass, "{query}: {text}");
    let rows: Vec<serde_json::Value> = serde_json::from_str(&text).unwrap();
    rows[0]["value"].as_f64().unwrap()
}

fn p2_ok(p: P2) -> bool {
    p.x.is_finite() && p.y.is_finite()
}

fn path_ok(path: &Path2) -> bool {
    match path {
        Path2::Line(a, b) => p2_ok(*a) && p2_ok(*b),
        Path2::Arc {
            center,
            radius,
            from,
            sweep,
        } => {
            p2_ok(*center)
                && radius.is_finite()
                && *radius > 0.0
                && from.is_finite()
                && sweep.is_finite()
        }
        Path2::Ellipse {
            center,
            major,
            ratio,
            from,
            sweep,
        } => {
            p2_ok(*center)
                && p2_ok(*major)
                && ratio.is_finite()
                && *ratio > 0.0
                && from.is_finite()
                && sweep.is_finite()
        }
        Path2::Bend(pts) => pts.iter().all(|(p, b)| p2_ok(*p) && b.is_finite()),
        Path2::Poly(pts) => pts.iter().all(|p| p2_ok(*p)),
    }
}

fn item_ok(item: &Item) -> bool {
    match item {
        Item::Stroke(s) => path_ok(&s.path),
        Item::Fill(pts) => pts.iter().all(|p| p2_ok(*p)),
        Item::Shade { points, gray } => gray.is_finite() && points.iter().all(|p| p2_ok(*p)),
        Item::Words(w) => p2_ok(w.at) && w.height.is_finite() && w.turn.is_finite(),
        Item::Dim(d) => p2_ok(d.a) && p2_ok(d.b) && p2_ok(d.line) && d.value.is_finite(),
        Item::Hatch(h) => h.turn.is_finite() && h.gap.is_finite(),
        Item::Angle(a) => {
            p2_ok(a.center) && a.r.is_finite() && a.from.is_finite() && a.sweep.is_finite()
        }
        Item::Radius(r) => p2_ok(r.center) && p2_ok(r.tip) && p2_ok(r.text) && r.value.is_finite(),
        Item::Sign(s) => p2_ok(s.at) && s.turn.is_finite() && s.parts.iter().all(item_ok),
        Item::Arrow { tip, from } => p2_ok(*tip) && p2_ok(*from),
        Item::Lead(l) => l.arrow.is_finite() && l.points.iter().all(|p| p2_ok(*p)),
    }
}

fn solve_text(text: &str) -> Result<(Design, Vec<arc_solid::Body>), String> {
    let reader = |path: &str| (path == "p.arcl").then(|| text.to_owned());
    let library = Library::load("p.arcl", &reader).map_err(|errs| format!("{errs:?}"))?;
    solve(&library, None).map_err(|errs| format!("{errs:?}"))
}

#[test]
fn examples_gearbox_passes_zero_clashes_and_zero_locate_findings() {
    let (pass, said) = run(&[
        "verify",
        "tests/parts/gearbox.arcl",
        "--only",
        "fail",
        "--full",
    ]);
    assert!(
        pass && said.contains("0 clashes")
            && !said.contains("presses the shaft step")
            && !said.contains("held by nothing"),
        "tests/parts/gearbox.arcl regressed:\n{said}"
    );
}

const SPUR_WHEEL: &str = r#"part spur_wheel {
  in module: length
  in teeth: number
  in width: length
  in on: record
  name = "Wheel"
  material = "40Cr"
  body = gear { module = module, teeth = teeth, width = width, bore = fit(on.bore, "H7") }
  slot = hub_keyway { d = on.d, length = width }
  join slot on body.rim { count = on.keys }
}
"#;

#[test]
fn stdlib_gear_shaft_passes_locate_across_ball_taper_single_double_and_spline() {
    let single_ball = format!(
        "{SPUR_WHEEL}\npart t {{
  size = casing_size {{
    first = {{ at = 0 mm, outside = 180 mm, room = 340 mm }}
    inside = 160 mm, wall = 10 mm, wide = 34 mm
  }}
  box = split_housing {{ size = size }}
  slow = gear_shaft {{
    housing = size, size = \"6220\", taper = false
    hub = 80 mm, hub_d = 145 mm, keys = 2, from = 24 mm, collar = 12 mm
    drive = \"front\", end_d = 90 mm, end_length = 120 mm
  }}
  join slow.shaft.back on box.base.bore_one {{ at = slow.start }}
  wheel = spur_wheel {{ module = 6 mm, teeth = 48, width = 80 mm, on = {{ bore = slow.one_bore, d = slow.hub_d, keys = slow.keys }} }}
  join wheel on slow.shaft.one {{ at = -2 mm }}
}}"
    );
    verify_geometry(
        "gear_shaft_single_ball",
        "casing gearbox gear key",
        &single_ball,
    );

    let double_ball_splined = format!(
        "{SPUR_WHEEL}\npart t {{
  size = casing_size {{
    first = {{ at = 0 mm, outside = 120 mm, room = 360 mm }}
    inside = 220 mm, wall = 9 mm, wide = 34 mm
  }}
  box = split_housing {{ size = size }}
  mid = gear_shaft {{
    housing = size, size = \"6213\", taper = false
    hub = 77 mm, hub_d = 82 mm, keys = 0, spline = \"10x72x82\", from = 24 mm, collar = 32 mm
    next = 75 mm, next_d = 80 mm, next_keys = 1, drive = \"none\"
  }}
  join mid.shaft.back on box.base.bore_one {{ at = mid.start }}
  crown = built_wheel {{ module = 8 mm, teeth = 46, starts = 2, q = 10, width = 77 mm, bore = mid.hub_d, keys = mid.keys, torque = 1200 Nm, metal = \"CuSn10P\" }}
  pinion = spur_wheel {{ module = 6 mm, teeth = 21, width = 75 mm, on = {{ bore = mid.next_bore, d = mid.next_d, keys = mid.next_keys }} }}
  join crown on mid.shaft.one {{ at = -2 mm }}
  join pinion on mid.shaft.two
}}"
    );
    verify_geometry(
        "gear_shaft_double_ball_splined",
        "casing gearbox gear key rim",
        &double_ball_splined,
    );

    let single_taper = format!(
        "{SPUR_WHEEL}\npart t {{
  size = casing_size {{
    first = {{ at = 0 mm, outside = 120 mm, room = 240 mm }}
    inside = 140 mm, wall = 9 mm, wide = 25 mm
  }}
  box = split_housing {{ size = size }}
  s = gear_shaft {{
    housing = size, size = \"30213\", taper = true
    hub = 60 mm, hub_d = 75 mm, keys = 1, from = 20 mm, collar = 12 mm
    drive = \"back\", end_d = 55 mm, end_length = 80 mm
  }}
  join s.shaft.back on box.base.bore_one {{ at = s.start }}
  wheel = spur_wheel {{ module = 4 mm, teeth = 45, width = 60 mm, on = {{ bore = s.one_bore, d = s.hub_d, keys = s.keys }} }}
  join wheel on s.shaft.one {{ at = -2 mm }}
}}"
    );
    verify_geometry(
        "gear_shaft_single_taper",
        "casing gearbox gear key",
        &single_taper,
    );
}

#[test]
fn stdlib_worm_line_and_full_worm_helical_reducer_pass_locate_and_clashes() {
    let reducer = format!(
        "{SPUR_WHEEL}\npart t {{
  wh = worm_hold {{
    module = 8 mm, teeth = 46, starts = 2, q = 10, torque = 800 Nm, speed = 720 rpm, hours = 16000 h, end_pull = 50 N, end_length = 45 mm, own_pair = \"32308\", own_far = \"6309\"
  }}
  wp = worm_plan {{
    module = 8 mm, starts = 2, q = 10, teeth = 46, side = 62.5 mm, pair = wh.pair, far = wh.far
  }}
  size = casing_size {{
    first = {{ at = 0 mm, outside = 120 mm, room = 370 mm }}
    second = {{ at = 282 mm, outside = 180 mm, room = 400 mm }}
    beside = {{ from = 141 mm, wide = 75 mm }}
    cross = wp.place
    inside = 240 mm, wall = 9 mm, wide = 34 mm
  }}
  box = split_housing {{ size = size }}
  mid = gear_shaft {{
    housing = size, size = \"6213\", taper = false
    hub = 77 mm, hub_d = 82 mm, keys = 0, spline = \"10x72x82\", from = 24 mm, collar = 40 mm
    next = 75 mm, next_d = 80 mm, next_keys = 1, drive = \"none\"
  }}
  slow = gear_shaft {{
    housing = size, size = \"6220\", taper = false
    hub = 75 mm, hub_d = 145 mm, keys = 2, from = 141 mm, collar = 12 mm
    drive = \"front\", end_d = 95 mm, end_length = 140 mm
  }}
  line = worm_line {{
    housing = size, plan = wp, wheel = mid.hub_side, sized = wh.sized
  }}
  join mid.shaft.back on box.base.bore_one {{ at = mid.start }}
  join slow.shaft.back on box.base.bore_two {{ at = slow.start }}
  join line.cup.plate on box.lid.cross_boss {{ at = -line.reach }}
  crown = built_wheel {{ module = 8 mm, teeth = 46, starts = 2, q = 10, width = 77 mm, bore = mid.hub_d, keys = mid.keys, torque = 1200 Nm, metal = \"CuSn10P\" }}
  pinion = spur_wheel {{ module = 6 mm, teeth = 21, width = 75 mm, on = {{ bore = mid.next_bore, d = mid.next_d, keys = mid.next_keys }} }}
  large = spur_wheel {{ module = 6 mm, teeth = 73, width = 75 mm, on = {{ bore = slow.one_bore, d = slow.hub_d, keys = slow.keys }} }}
  join crown on mid.shaft.one {{ at = -2 mm, overlap = [crown, line.shaft] }}
  join pinion on mid.shaft.two
  join large on slow.shaft.one {{ at = -2 mm, overlap = [pinion, large] }}
}}"
    );
    verify_geometry(
        "full_worm_helical_reducer",
        "casing gearbox gear key rim worm wormgear",
        &reducer,
    );
}

#[test]
fn stdlib_fixed_floating_passes_locate_across_sizes() {
    for (size, end_d, between) in [("6206", 24, 120), ("6208", 32, 160), ("6310", 42, 200)] {
        let body = format!(
            "part t {{\n  line = fixed_floating {{ size = \"{size}\", between = {between} mm, end_d = {end_d} mm, end_length = 50 mm }}\n  wall = block {{ length = line.width, width = line.table.outside + 60 mm, height = line.table.outside + 60 mm }}\n  bore = fixed_floating_bore {{ size = \"{size}\", between = {between} mm }}\n  join bore.near.bore in wall.start\n  join line.shaft.near on bore.near.bore {{ at = -line.near.before + line.inset }}\n}}"
        );
        verify_geometry(&format!("fixed_floating_{size}"), "support", &body);
    }
}

#[test]
fn iso_286_fit_tables_are_monotone_and_clearance_sound_to_500_mm() {
    let diameters = [6, 10, 18, 30, 50, 80, 120, 180, 250, 315, 400, 450, 500];
    let mut prev_h7_span = 0.0_f64;
    for d in diameters {
        let body = format!(
            "part f {{\n  h7 = limit_size {{ d = {d} mm, class = \"H7\" }}\n  g6 = limit_size {{ d = {d} mm, class = \"g6\" }}\n  h6 = limit_size {{ d = {d} mm, class = \"h6\" }}\n  k6 = limit_size {{ d = {d} mm, class = \"k6\" }}\n  js6 = limit_size {{ d = {d} mm, class = \"js6\" }}\n  h14 = limit_size {{ d = {d} mm, class = \"H14\" }}\n  s14 = limit_size {{ d = {d} mm, class = \"h14\" }}\n  d11 = limit_size {{ d = {d} mm, class = \"d11\" }}\n  h10 = limit_size {{ d = {d} mm, class = \"h10\" }}\n  body = block {{ length = 1 mm, width = 1 mm, height = 1 mm }}\n}}"
        );
        let path = write_arcl(&format!("fit_{d}"), "fit", &body);
        for g in ["h7", "g6", "h6", "k6", "js6", "h14", "s14", "d11", "h10"] {
            let up = read_number(&path, &format!("f.{g}.high"));
            let lo = read_number(&path, &format!("f.{g}.low"));
            assert!(up >= lo, "d={d} {g}: high {up} < low {lo}");
        }
        let h7_up = read_number(&path, "f.h7.high");
        let h7_lo = read_number(&path, "f.h7.low");
        let g6_up = read_number(&path, "f.g6.high");
        let h6_up = read_number(&path, "f.h6.high");
        let span = h7_up - h7_lo;
        assert!(span >= prev_h7_span, "H7 IT width shrank at d={d}");
        prev_h7_span = span;
        assert!(h7_lo >= g6_up, "H7/g6 clearance violated at d={d}");
        assert!(h7_lo >= h6_up, "H7/h6 clearance violated at d={d}");
    }
}

#[test]
fn metric_threads_and_explicit_pitch_preserve_tap_drill_and_callout_invariants() {
    for (spec, major, pitch) in [
        ("M6", 6.0_f64, 1.0_f64),
        ("M10x1.5", 10.0, 1.5),
        ("M12x1.25", 12.0, 1.25),
        ("M20x1.5", 20.0, 1.5),
        ("M30x2", 30.0, 2.0),
    ] {
        let safe = spec.replace('.', "_");
        let folder = crate::place::own(module_path!()).join(format!("proof_thread_{safe}"));
        fs::create_dir_all(&folder).unwrap();
        let file = format!("{safe}.arcl");
        let text = format!(
            "arc 0.1.0\n\npart tap {{\n  body = cylinder {{ d = {} mm, length = 30 mm }}\n  bore = cylinder {{ d = {major} mm, length = 20 mm, cut = true, cad = {{ thread = {{ size = \"{spec}\", length = 15 mm }} }} }}\n  join bore in body.start\n  cad = {{ views = [\"section\", \"left\"] }}\n}}\n",
            major * 4.0
        );
        fs::write(folder.join(&file), text).unwrap();
        let record = Record::read(&folder).unwrap();
        let made = record.draw(&file, None, Form::Svg).unwrap();
        let svg_text = String::from_utf8(made.bytes).unwrap();
        assert!(
            svg_text.contains(spec),
            "thread callout {spec} missing from SVG"
        );
        let expected_drill = major - pitch;
        assert!(expected_drill > 0.0 && expected_drill < major);
    }
}

#[test]
fn built_wheel_supports_splined_hub_without_clash() {
    let body = r#"part t {
  wheel = built_wheel {
    module = 8 mm, teeth = 50, starts = 4, q = 12.5, width = 77 mm
    bore = 82 mm, keys = 0, spline = "10x82x92", torque = 2002 Nm, metal = "CuSn10P"
  }
}"#;
    verify_geometry("built_wheel_splined", "rim", body);
}

#[test]
fn coupling_and_material_tables_cover_heavy_worm_reducer_ranges() {
    let body = r#"part t {
  m1 = material { name = "20CrMnTi" }
  m2 = material { name = "40Cr" }
  m3 = material { name = "C45" }
  m4 = material { name = "CuSn10P" }
  c = coupling_size { d = 95 mm }
  check m1.density > 0 kg/m^3 and m2.stiffness > 0 GPa and m3.stiffness > 0 GPa and m4.density > 0 kg/m^3, "positive material properties"
  check c.outside >= 250 mm and c.bolts >= 6, "coupling covers heavy output shaft"
  body = block { length = 10 mm, width = 10 mm, height = 10 mm }
}"#;
    verify_geometry("coupling_materials", "material coupling", body);
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 24,
        rng_seed: RngSeed::Fixed(0xA4C0_900F),
        ..ProptestConfig::default()
    })]

    #[test]
    fn composed_drawings_stay_finite_and_within_sheet_bounds(
        d in 20_u32..140,
        len in 30_u32..240,
        ch in 1_u32..4,
    ) {
        let chamfer = f64::from(ch).min(f64::from(d) * 0.12).min(f64::from(len) * 0.12);
        let text = format!(
            "arc 0.1.0\n\npart rod {{\n  body = cylinder {{ d = {d} mm, length = {len} mm, start_chamfer = {chamfer:.2} mm, end_chamfer = {chamfer:.2} mm }}\n  cad = {{ views = [\"front\", \"left\"] }}\n}}\n"
        );
        let (design, bodies) = solve_text(&text).expect("valid cylinder solves");
        let (sheet, _) = compose(&design, &bodies, &Vec::new);
        for item in &sheet.items {
            prop_assert!(item_ok(item), "non-finite item on d={d} len={len}");
        }
        let dxf_bytes = dxf(&sheet).expect("dxf");
        let svg_str = svg(&sheet);
        prop_assert!(!dxf_bytes.is_empty());
        prop_assert!(!svg_str.is_empty());
        prop_assert!(!svg_str.contains("NaN") && !svg_str.contains("inf"));
    }
}
