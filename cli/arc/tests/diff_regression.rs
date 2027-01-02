use arc_cli::cmd::diff::EXIT_BREAKING;
use arc_cli::{EXIT_OK, run_cli};
use arc_sys::fs::{Fs, MemFs};
use arc_sys::io::json::{JsonVal, parse_json};

fn args(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

fn write_file(fs: &mut MemFs, path: &str, content: &str) {
    assert!(fs.write_atomic(path, content.as_bytes()).is_ok());
}

fn parse_out(stdout: &str) -> JsonVal {
    assert!(parse_json(stdout).is_ok(), "invalid json:\n{stdout}");
    parse_json(stdout).unwrap_or(JsonVal::Null)
}

fn field<'a>(val: &'a JsonVal, key: &str) -> &'a JsonVal {
    assert!(val.get(key).is_some(), "missing key `{key}` in {val:?}");
    val.get(key).unwrap_or(&JsonVal::Null)
}

fn as_bool(val: &JsonVal) -> bool {
    assert!(matches!(val, JsonVal::Bool(_)), "expected bool, got {val:?}");
    matches!(val, JsonVal::Bool(true))
}

fn as_num(val: &JsonVal) -> f64 {
    assert!(matches!(val, JsonVal::Num(_) | JsonVal::Int(_)), "expected number, got {val:?}");
    match val {
        JsonVal::Num(n) => *n,
        JsonVal::Int(i) => f64::from(i32::try_from(*i).unwrap_or(0)),
        _ => 0.0,
    }
}

fn as_arr(val: &JsonVal) -> &[JsonVal] {
    assert!(matches!(val, JsonVal::Array(_)), "expected array, got {val:?}");
    match val {
        JsonVal::Array(items) => items.as_slice(),
        _ => &[],
    }
}

fn as_str(val: &JsonVal) -> &str {
    assert!(matches!(val, JsonVal::Str(_)), "expected string, got {val:?}");
    match val {
        JsonVal::Str(s) => s.as_str(),
        _ => "",
    }
}

const BRACKET_A: &str = r#"use std.mcad.shape.{block}

pub part Bracket() {
    material = "Al6061-T6"
    base = block(length: 120 mm, width: 40 mm, height: 20 mm)
}
"#;

const BRACKET_B_LEN: &str = r#"use std.mcad.shape.{block}

pub part Bracket() {
    material = "Al6061-T6"
    base = block(length: 125 mm, width: 40 mm, height: 20 mm)
}
"#;

const PLATE_BORE_A: &str = r#"use std.mcad.shape.{block, cylinder}

pub part Plate() {
    material = "Al6061-T6"
    base = block(length: 100 mm, width: 60 mm, height: 10 mm)
    bore = cut(cylinder(d: 10 mm, length: 10 mm))
    join bore in base.top { centred = true }
}
"#;

const PLATE_BORE_B: &str = r#"use std.mcad.shape.{block, cylinder}

pub part Plate() {
    material = "Al6061-T6"
    base = block(length: 100 mm, width: 60 mm, height: 10 mm)
    bore = cut(cylinder(d: 14 mm, length: 10 mm))
    join bore in base.top { centred = true }
}
"#;

const PAIR_CLEAR: &str = r#"use std.mcad.shape.{block}

pub part Left() {
    body = block(length: 40 mm, width: 40 mm, height: 20 mm)
}

pub part Right() {
    body = block(length: 40 mm, width: 40 mm, height: 20 mm)
}

pub part Unit() {
    a = Left()
    b = Right()
    join b on a
}
"#;

const PAIR_CLASH: &str = r#"use std.mcad.shape.{block, cylinder}

part Stud() {
    body = cylinder(d: 20.5 mm, length: 30 mm)
}

pub part Press() {
    plate = block(length: 80 mm, width: 80 mm, height: 20 mm)
    bore = cut(cylinder(d: 20 mm, length: 20 mm))
    join bore in plate.top { centred = true }
    stud = Stud()
    join stud on plate.top { centred = true, lift = -10 mm }
}
"#;

const PRESS_CLEAR: &str = r#"use std.mcad.shape.{block, cylinder}

part Stud() {
    body = cylinder(d: 19.5 mm, length: 30 mm)
}

pub part Press() {
    plate = block(length: 80 mm, width: 80 mm, height: 20 mm)
    bore = cut(cylinder(d: 20 mm, length: 20 mm))
    join bore in plate.top { centred = true }
    stud = Stud()
    join stud on plate.top { centred = true, lift = -10 mm }
}
"#;

const UNIT_WITH_EXTRA: &str = r#"use std.mcad.shape.{block}

pub part Left() {
    body = block(length: 40 mm, width: 40 mm, height: 20 mm)
}

pub part Right() {
    body = block(length: 40 mm, width: 40 mm, height: 20 mm)
}

pub part Cap() {
    body = block(length: 20 mm, width: 20 mm, height: 10 mm)
}

pub part Unit() {
    a = Left()
    b = Right()
    c = Cap()
    join b on a
    join c on b
}
"#;

#[test]
fn identical_solids_have_zero_geometry_and_stroke_changes() {
    let mut fs = MemFs::new();
    write_file(&mut fs, "a.arcl", BRACKET_A);
    write_file(&mut fs, "b.arcl", BRACKET_A);

    let out = run_cli(&args(&["diff", "a.arcl", "b.arcl", "--strict", "--json"]), &mut fs);
    assert_eq!(out.exit_code, EXIT_OK, "stderr: {}", out.stderr);
    let root = parse_out(&out.stdout);
    assert!(as_bool(field(&root, "identical")), "{}", out.stdout);
    let geom = field(&root, "geometry");
    assert_eq!(as_num(field(geom, "changed_bodies")), 0.0);
    assert_eq!(as_num(field(geom, "clashes_a")), 0.0);
    assert_eq!(as_num(field(geom, "clashes_b")), 0.0);
    let draw = field(&root, "drawing_2d");
    assert!(as_arr(field(draw, "changed_views")).is_empty(), "{}", out.stdout);
    assert!(as_arr(field(draw, "part_views")).is_empty(), "{}", out.stdout);
}

#[test]
fn internal_bore_change_caught_with_zero_bbox_delta_and_crop_box() {
    let mut fs = MemFs::new();
    write_file(&mut fs, "a.arcl", PLATE_BORE_A);
    write_file(&mut fs, "b.arcl", PLATE_BORE_B);

    let out = run_cli(&args(&["diff", "a.arcl", "b.arcl", "--json"]), &mut fs);
    assert_eq!(out.exit_code, EXIT_OK, "stderr: {}", out.stderr);
    let root = parse_out(&out.stdout);
    assert!(!as_bool(field(&root, "identical")), "{}", out.stdout);

    let geom = field(&root, "geometry");
    assert_eq!(as_num(field(geom, "changed_bodies")), 1.0, "{}", out.stdout);
    let body = as_arr(field(geom, "bodies"))
        .first()
        .unwrap_or(&JsonVal::Null);
    assert!(as_bool(field(body, "changed_geometry")), "{body:?}");
    let vol_delta = as_num(field(body, "volume_delta_mm3"));
    assert!(vol_delta < -500.0, "expected negative bore volume delta, got {vol_delta}");
    let bd = as_arr(field(body, "bbox_delta_mm"));
    for item in bd {
        assert!(as_num(item).abs() < 1e-3, "expected zero outer bbox delta, got {bd:?}");
    }

    let draw = field(&root, "drawing_2d");
    let changed_views = as_arr(field(draw, "changed_views"));
    assert!(!changed_views.is_empty(), "{}", out.stdout);
    for view in as_arr(field(draw, "views")) {
        if as_str(field(view, "status")) == "changed" {
            let bb = as_arr(field(view, "bbox_mm"));
            let cb = as_arr(field(view, "crop_box_mm"));
            assert_eq!(bb.len(), 4);
            assert_eq!(cb.len(), 4);
            assert!(as_num(cb.first().unwrap_or(&JsonVal::Null)) <= as_num(bb.first().unwrap_or(&JsonVal::Null)));
            assert!(as_num(cb.get(2).unwrap_or(&JsonVal::Null)) >= as_num(bb.get(2).unwrap_or(&JsonVal::Null)));
        }
    }
    assert!(!as_arr(field(draw, "part_views")).is_empty(), "{}", out.stdout);
}

#[test]
fn x_resize_changes_front_and_top_while_left_stays_unchanged() {
    let mut fs = MemFs::new();
    write_file(&mut fs, "a.arcl", BRACKET_A);
    write_file(&mut fs, "b.arcl", BRACKET_B_LEN);

    let json = run_cli(&args(&["diff", "a.arcl", "b.arcl", "--json"]), &mut fs);
    assert_eq!(json.exit_code, EXIT_OK, "stderr: {}", json.stderr);
    let root = parse_out(&json.stdout);
    let draw = field(&root, "drawing_2d");
    let changed: Vec<&str> = as_arr(field(draw, "changed_views"))
        .iter()
        .map(as_str)
        .collect();
    assert!(changed.contains(&"front"), "{}", json.stdout);
    assert!(changed.contains(&"top"), "{}", json.stdout);
    assert!(!changed.contains(&"left"), "left view should stay unchanged: {}", json.stdout);

    let text = run_cli(&args(&["diff", "a.arcl", "b.arcl"]), &mut fs);
    assert_eq!(text.exit_code, EXIT_OK, "stderr: {}", text.stderr);
    assert!(text.stdout.contains("geometry (3D):"), "{}", text.stdout);
    assert!(text.stdout.contains("drawing (2D"), "{}", text.stdout);
    assert!(text.stdout.contains("front: changed ("), "{}", text.stdout);
    assert!(text.stdout.contains("left: unchanged (0 strokes changed)"), "{}", text.stdout);
    assert!(text.stdout.contains("bbox ["), "{}", text.stdout);
    assert!(text.stdout.contains("crop ["), "{}", text.stdout);
}

#[test]
fn introduced_clash_is_breaking_under_strict() {
    let mut fs = MemFs::new();
    write_file(&mut fs, "a.arcl", PRESS_CLEAR);
    write_file(&mut fs, "b.arcl", PAIR_CLASH);

    let out = run_cli(&args(&["diff", "a.arcl", "b.arcl", "--strict", "--json"]), &mut fs);
    assert_eq!(out.exit_code, EXIT_BREAKING, "stdout: {}\nstderr: {}", out.stdout, out.stderr);
    let root = parse_out(&out.stdout);
    let geom = field(&root, "geometry");
    assert_eq!(as_num(field(geom, "clashes_a")), 0.0, "{}", out.stdout);
    assert_eq!(as_num(field(geom, "clashes_b")), 1.0, "{}", out.stdout);
    assert_eq!(as_arr(field(geom, "introduced_clashes")).len(), 1, "{}", out.stdout);
    let dis = field(geom, "disassembly");
    assert!(matches!(field(dis, "complete_a"), JsonVal::Bool(_)));
    assert!(matches!(field(dis, "complete_b"), JsonVal::Bool(_)));
    assert!(as_num(field(&root, "breaking_count")) >= 1.0, "{}", out.stdout);
}

#[test]
fn added_and_removed_bodies_are_tracked_in_geometry_and_part_views() {
    let mut fs = MemFs::new();
    write_file(&mut fs, "a.arcl", PAIR_CLEAR);
    write_file(&mut fs, "b.arcl", UNIT_WITH_EXTRA);

    let out = run_cli(&args(&["diff", "a.arcl", "b.arcl", "--json"]), &mut fs);
    assert_eq!(out.exit_code, EXIT_OK, "stderr: {}", out.stderr);
    let root = parse_out(&out.stdout);
    let geom = field(&root, "geometry");
    assert_eq!(as_arr(field(geom, "added_bodies")).len(), 1, "{}", out.stdout);
    assert!(as_arr(field(geom, "removed_bodies")).is_empty(), "{}", out.stdout);
    let draw = field(&root, "drawing_2d");
    assert!(!as_arr(field(draw, "part_views")).is_empty(), "{}", out.stdout);
}

#[test]
fn changed_iso_fit_class_at_same_nominal_is_detected() {
    let before = r#"use std.mcad.shape.{cylinder}

pub part BearingSeat() {
    body = cylinder(d: 25 mm @ H8, length: 20 mm)
}
"#;
    let tightened = r#"use std.mcad.shape.{cylinder}

pub part BearingSeat() {
    body = cylinder(d: 25 mm @ H7, length: 20 mm)
}
"#;
    let shifted = r#"use std.mcad.shape.{cylinder}

pub part BearingSeat() {
    body = cylinder(d: 25 mm @ p6, length: 20 mm)
}
"#;
    let mut fs = MemFs::new();
    write_file(&mut fs, "before.arcl", before);
    write_file(&mut fs, "tightened.arcl", tightened);
    write_file(&mut fs, "shifted.arcl", shifted);

    let out_tight = run_cli(&args(&["diff", "before.arcl", "tightened.arcl", "--strict", "--json"]), &mut fs);
    assert_eq!(out_tight.exit_code, EXIT_BREAKING, "stdout: {}\nstderr: {}", out_tight.stdout, out_tight.stderr);
    let root_tight = parse_out(&out_tight.stdout);
    assert!(!as_bool(field(&root_tight, "identical")), "{}", out_tight.stdout);
    assert!(as_num(field(&root_tight, "breaking_count")) >= 1.0, "{}", out_tight.stdout);

    let out_shift = run_cli(&args(&["diff", "tightened.arcl", "shifted.arcl", "--json"]), &mut fs);
    assert_eq!(out_shift.exit_code, EXIT_OK, "stderr: {}", out_shift.stderr);
    let root_shift = parse_out(&out_shift.stdout);
    assert!(!as_bool(field(&root_shift, "identical")), "{}", out_shift.stdout);
    assert!(!as_arr(field(&root_shift, "changes")).is_empty(), "{}", out_shift.stdout);
}

#[test]
fn prove_supports_constant_fit_and_tolerance_limits() {
    let source = r#"pub part FitCheck() {
    bore = 25 mm @ H7
    shaft = 25 mm @ g6
    require bore.min - shaft.max > 0 mm
}

test "h7_g6_clearance_positive" (wear: Length in 0 mm..0.005 mm) {
    (25 mm @ H7).min - (25 mm @ g6).max + wear >= 0.007 mm
}

test "bilateral_tol_limit" (delta: Length in 0 mm..0.01 mm) {
    (40 mm +- 0.1 mm).max + delta <= 40.12 mm
}
"#;
    let mut fs = MemFs::new();
    write_file(&mut fs, "fit.arcl", source);
    let out = run_cli(&args(&["test", "fit.arcl", "--json"]), &mut fs);
    assert_eq!(out.exit_code, EXIT_OK, "stdout: {}\nstderr: {}", out.stdout, out.stderr);
    assert!(out.stdout.contains("proved"), "{}", out.stdout);
}
