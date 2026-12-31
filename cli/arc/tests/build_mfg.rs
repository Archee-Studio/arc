use arc_cli::{EXIT_FAIL, EXIT_OK, run_cli};
use arc_sys::fs::{Fs, MemFs};
use arc_sys::io::json::parse_json;

const SHAFT_SRC: &str = r#"use std.mcad.shape.{cylinder}

pub part DriveShaft() {
    material = "C45"
    s_end_r = cylinder(d: 40 mm, length: 3.25 mm, start_chamfer: 1.5 mm)
    s_clip_r = cylinder(d: 37.5 mm, length: 1.75 mm)
    s_brg_r = cylinder(d: 40 mm @ k6, length: 18 mm)
    s_mid = cylinder(d: 50 mm @ p6, length: 40 mm)
    s_brg_l = cylinder(d: 40 mm @ k6, length: 18 mm)
    s_end_l = cylinder(d: 40 mm, length: 4 mm, end_chamfer: 1.5 mm)
    join s_clip_r on s_end_r.end
    join s_brg_r on s_clip_r.end
    join s_mid on s_brg_r.end
    join s_brg_l on s_mid.end
    join s_end_l on s_brg_l.end
}
"#;

const TOOTHED_SRC: &str = r#"use std.mcad.shape.{cylinder, tube}
use std.paper.sheet.{Cad}

pub part ToothedShaft() {
    material = "C45"
    cad = Cad { whole: true, kind: "turned" }
    core = cylinder(d: 30 mm, length: 28 mm)
    teeth = tube(d: 40 mm, bore: 30 mm, length: 28 mm, cad: Cad { kind: "toothed" })
    join teeth on core
}
"#;

const HOUSING_SRC: &str = r#"use std.mcad.shape.{block}

pub part CasingBody() {
    material = "GX15-32"
    shell = block(200 mm, 120 mm, 100 mm)
}
"#;

const BRACKET_SRC: &str = r#"use std.mcad.shape.{block}

pub part Bracket() {
    material = "Al6061-T6"
    base = block(120 mm, 40 mm, 20 mm)
}
"#;

const NO_SOLID_SRC: &str = r#"pub part Valve(p: Pressure = 10 MPa per "spec") {
    require p > 0 MPa, "positive"
}
"#;

fn args(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

fn read_text(fs: &MemFs, path: &str) -> String {
    let bytes = fs.read(path).unwrap_or_default();
    String::from_utf8_lossy(&bytes).into_owned()
}

fn make_fs() -> MemFs {
    let mut fs = MemFs::new();
    for (name, src) in [
        ("shaft.arcl", SHAFT_SRC),
        ("toothed.arcl", TOOTHED_SRC),
        ("housing.arcl", HOUSING_SRC),
        ("bracket.arcl", BRACKET_SRC),
        ("valve.arcl", NO_SOLID_SRC),
    ] {
        assert!(fs.write_atomic(name, src.as_bytes()).is_ok());
    }
    fs
}

#[test]
fn emit_nc_writes_verified_gcode_and_manifest() {
    let mut fs = make_fs();
    let out = run_cli(&args(&["build", "shaft.arcl", "--emit", "nc", "-o", "out"]), &mut fs);
    assert_eq!(out.exit_code, EXIT_OK, "{}", out.stderr);
    let digest = out
        .stdout
        .lines()
        .find_map(|line| line.split("world_digest=").nth(1))
        .unwrap_or_default();
    let raw = read_text(&fs, "out/cam/manifest.json");
    let json = parse_json(&raw);
    assert!(json.is_ok(), "{json:?}\n{raw}");
    let Ok(doc) = json else { return };
    assert_eq!(doc.get("schema").and_then(|v| v.as_str()), Some("arc.cam.turn.0.1.0"));
    assert_eq!(doc.get("world_digest").and_then(|v| v.as_str()), Some(digest));
    assert_eq!(doc.get("gouge_count").and_then(|v| v.as_i64()), Some(0));
    let parts = doc.get("parts").and_then(|v| v.as_array()).unwrap_or(&[]);
    assert_eq!(parts.len(), 2, "{raw}");
    for part in parts {
        assert_eq!(part.get("gouge_count").and_then(|v| v.as_i64()), Some(0));
        let rel = part.get("file").and_then(|v| v.as_str()).unwrap_or_default();
        assert!(rel.starts_with("cam/") && rel.ends_with(".nc"), "{rel}");
        let nc = read_text(&fs, &format!("out/{rel}"));
        assert!(nc.starts_with("%\n") && nc.trim_end().ends_with('%'), "{nc}");
        assert!(nc.contains("G96 ") && nc.contains("G50 ") && nc.contains("G01 "), "{nc}");
    }
    let out2 = run_cli(&args(&["build", "shaft.arcl", "--emit", "nc", "-o", "out2"]), &mut fs);
    assert_eq!(out2.exit_code, EXIT_OK, "{}", out2.stderr);
    assert_eq!(raw, read_text(&fs, "out2/cam/manifest.json"));
}

#[test]
fn emit_nc_skips_toothed_and_non_turned_parts() {
    let mut fs = make_fs();
    let toothed = run_cli(&args(&["build", "toothed.arcl", "--emit", "nc", "-o", "t"]), &mut fs);
    assert_eq!(toothed.exit_code, EXIT_OK, "{}", toothed.stderr);
    let t_raw = read_text(&fs, "t/cam/manifest.json");
    assert!(t_raw.contains("teeth") && t_raw.contains("\"program_count\": 0"), "{t_raw}");
    assert!(t_raw.contains("\"gouge_count\": 0"), "{t_raw}");

    let bracket = run_cli(&args(&["build", "bracket.arcl", "--emit", "nc", "-o", "b"]), &mut fs);
    assert_eq!(bracket.exit_code, EXIT_OK, "{}", bracket.stderr);
    let b_raw = read_text(&fs, "b/cam/manifest.json");
    assert!(
        b_raw.contains("\"program_count\": 1")
            && b_raw.contains("\"process\": \"mill\"")
            && b_raw.contains("\"gouge_count\": 0"),
        "{b_raw}"
    );
}

#[test]
fn emit_cast_writes_proof_for_housing_and_fallback_bodies() {
    let mut fs = make_fs();
    let out = run_cli(&args(&["build", "housing.arcl", "--emit", "cast", "-o", "h"]), &mut fs);
    assert_eq!(out.exit_code, EXIT_OK, "{}", out.stderr);
    let digest = out
        .stdout
        .lines()
        .find_map(|line| line.split("world_digest=").nth(1))
        .unwrap_or_default();
    let raw = read_text(&fs, "h/cast/cast_proof.json");
    let json = parse_json(&raw);
    assert!(json.is_ok(), "{json:?}\n{raw}");
    let Ok(doc) = json else { return };
    assert_eq!(doc.get("schema").and_then(|v| v.as_str()), Some("arc.cast_proof.0.1.0"));
    assert_eq!(doc.get("world_digest").and_then(|v| v.as_str()), Some(digest));
    assert_eq!(doc.get("selection").and_then(|v| v.as_str()), Some("cast_housing"));
    let summary = doc.get("summary");
    assert_eq!(summary.and_then(|v| v.get("part_count")).and_then(|v| v.as_i64()), Some(1));
    assert!(summary.and_then(|v| v.get("pass")).and_then(|v| v.as_bool()) == Some(false));
    let parts = doc.get("parts").and_then(|v| v.as_array()).unwrap_or(&[]);
    let first = parts.first();
    assert_eq!(first.and_then(|v| v.get("process")).and_then(|v| v.as_str()), Some("sand_cast_iron"));
    assert!(first.and_then(|v| v.get("draft")).and_then(|v| v.get("zero_draft_faces")).and_then(|v| v.as_i64()).unwrap_or(0) > 0);

    let bracket = run_cli(&args(&["build", "bracket.arcl", "--emit", "cast", "-o", "b"]), &mut fs);
    assert_eq!(bracket.exit_code, EXIT_OK, "{}", bracket.stderr);
    let b_raw = read_text(&fs, "b/cast/cast_proof.json");
    assert!(b_raw.contains("\"selection\": \"all_bodies\""), "{b_raw}");
    assert!(b_raw.contains("\"process\": \"die_cast_aluminum\""), "{b_raw}");
}

#[test]
fn default_build_skips_mfg_and_empty_design_is_refused() {
    let mut fs = make_fs();
    let def = run_cli(&args(&["build", "housing.arcl", "-o", "def"]), &mut fs);
    assert_eq!(def.exit_code, EXIT_OK, "{}", def.stderr);
    assert!(!fs.exists("def/cam/manifest.json").unwrap_or(true));
    assert!(!fs.exists("def/cast/cast_proof.json").unwrap_or(true));

    for fmt in ["nc", "cast"] {
        let out = run_cli(&args(&["build", "valve.arcl", "--emit", fmt, "-o", "v"]), &mut fs);
        assert_eq!(out.exit_code, EXIT_FAIL, "{fmt}: {}", out.stdout);
        assert!(out.stderr.contains("has no solid"), "{fmt}: {}", out.stderr);
    }
}
