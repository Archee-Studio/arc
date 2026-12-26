use crate::judge::root;
use std::fs;
use std::process::Command;

use serde_json::Value;

fn verify(name: &str, body: &str, pack: &str) -> (i32, Value) {
    let dir = crate::place::own(module_path!()).join("dfm_packs");
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{name}.arcl"));
    fs::write(&path, format!("arc 0.1.0\n\n{body}")).unwrap();
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .current_dir(root())
        .args(["verify", path.to_str().unwrap(), pack, "--json"])
        .output()
        .unwrap();
    let stdout = String::from_utf8(done.stdout).unwrap();
    let stderr = String::from_utf8(done.stderr).unwrap();
    assert!(stderr.is_empty(), "{name}: stderr={stderr}");
    let report: Value = serde_json::from_str(&stdout)
        .unwrap_or_else(|err| panic!("{name}: invalid json {err}: {stdout}"));
    (done.status.code().unwrap(), report)
}

fn failed_rules(report: &Value) -> Vec<&str> {
    report["rules"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|verdict| verdict["pass"] == false)
        .map(|verdict| verdict["rule"].as_str().unwrap())
        .collect()
}

fn rule_count(report: &Value) -> usize {
    report["rules"].as_array().unwrap().len()
}

#[test]
fn cnc_pack_passes_compliant_design_and_catches_violations() {
    let good = r#"part wall {
  in material: text
  in thickness: length
}

part pocket {
  in width: length
  in depth: length
  in corner_radius: length
}

part thread {
  in d: length
  in length: length
}

part asm {
  base = block { length = 30 mm, width = 30 mm, height = 20 mm }
  sleeve = tube { d = 20 mm, bore = 18 mm, length = 16 mm }
  bore = cylinder { d = 6 mm, length = 16 mm, cut = true }
  metal = wall { material = "metal", thickness = 1.2 mm }
  plastic = wall { material = "plastic", thickness = 2.0 mm }
  cav = pocket { width = 10 mm, depth = 20 mm, corner_radius = 8 mm }
  tap = thread { d = 6 mm, length = 12 mm }
  join sleeve on base.top
  join bore in base.end
}
"#;
    let (code, report) = verify("cnc_good", good, "std/dfm_cnc.arql");
    assert_eq!(code, 0, "{report}");
    assert_eq!(rule_count(&report), 8, "{report}");
    assert!(failed_rules(&report).is_empty(), "{report}");

    let bad = r#"part wall {
  in material: text
  in thickness: length
}

part pocket {
  in width: length
  in depth: length
  in corner_radius: length
}

part thread {
  in d: length
  in length: length
}

part asm {
  base = block { length = 30 mm, width = 30 mm, height = 20 mm }
  sleeve = tube { d = 20 mm, bore = 18.8 mm, length = 16 mm }
  deep_hole = cylinder { d = 2.0 mm, length = 26 mm, cut = true }
  metal = wall { material = "metal", thickness = 0.6 mm }
  plastic = wall { material = "plastic", thickness = 1.0 mm }
  cav = pocket { width = 5 mm, depth = 30 mm, corner_radius = 3 mm }
  tap = thread { d = 6 mm, length = 24 mm }
  join sleeve on base.top
  join deep_hole in base.end
}
"#;
    let (code, report) = verify("cnc_bad", bad, "std/dfm_cnc.arql");
    assert_eq!(code, 1, "{report}");
    let mut failed = failed_rules(&report);
    failed.sort_unstable();
    assert_eq!(
        failed,
        vec![
            "cnc_corner_radius_vs_depth",
            "cnc_hole_depth_ratio",
            "cnc_hole_diameter_min",
            "cnc_metal_wall_min",
            "cnc_plastic_wall_min",
            "cnc_pocket_depth_ratio",
            "cnc_thread_length_band",
            "cnc_tube_wall_min",
        ]
    );
}

#[test]
fn sheet_pack_passes_compliant_design_and_catches_violations() {
    let good = r#"part sheet {
  in t: length
}

part sheet_feature {
  in t: length
  in dist_to_bend: length
}

part bend {
  in radius: length
}

part sheet_countersink {
  in t: length
  in depth: length
  in to_edge: length
  in to_bend: length
}

part sheet_hole {
  in cut: text
  in d: length
  in t: length
}

part bend_relief {
  in radius: length
  in depth: length
}

part bracket {
  plate = sheet { t = 2.0 mm }
  feat = sheet_feature { t = 2.0 mm, dist_to_bend = 10 mm }
  flange = bend { radius = 1.0 mm }
  csk = sheet_countersink { t = 2.0 mm, depth = 1.0 mm, to_edge = 10 mm, to_bend = 8 mm }
  laser = sheet_hole { cut = "laser", d = 1.5 mm, t = 2.0 mm }
  water = sheet_hole { cut = "waterjet", d = 2.0 mm, t = 2.0 mm }
  router = sheet_hole { cut = "router", d = 4.0 mm, t = 2.0 mm }
  relief = bend_relief { radius = 1.0 mm, depth = 2.0 mm }
}
"#;
    let (code, report) = verify("sheet_good", good, "std/dfm_sheet.arql");
    assert_eq!(code, 0, "{report}");
    assert_eq!(rule_count(&report), 8, "{report}");
    assert!(failed_rules(&report).is_empty(), "{report}");

    let bad = r#"part sheet {
  in t: length
}

part sheet_feature {
  in t: length
  in dist_to_bend: length
}

part bend {
  in radius: length
}

part sheet_countersink {
  in t: length
  in depth: length
  in to_edge: length
  in to_bend: length
}

part sheet_hole {
  in cut: text
  in d: length
  in t: length
}

part bend_relief {
  in radius: length
  in depth: length
}

part bracket {
  plate = sheet { t = 0.4 mm }
  feat = sheet_feature { t = 2.0 mm, dist_to_bend = 4 mm }
  flange = bend { radius = 0.5 mm }
  csk = sheet_countersink { t = 2.0 mm, depth = 1.5 mm, to_edge = 4 mm, to_bend = 2 mm }
  laser = sheet_hole { cut = "laser", d = 0.6 mm, t = 2.0 mm }
  water = sheet_hole { cut = "waterjet", d = 1.2 mm, t = 2.0 mm }
  router = sheet_hole { cut = "router", d = 2.5 mm, t = 2.0 mm }
  relief = bend_relief { radius = 1.0 mm, depth = 1.2 mm }
}
"#;
    let (code, report) = verify("sheet_bad", bad, "std/dfm_sheet.arql");
    assert_eq!(code, 1, "{report}");
    let mut failed = failed_rules(&report);
    failed.sort_unstable();
    assert_eq!(
        failed,
        vec![
            "sheet_bend_radius_min",
            "sheet_bend_relief_depth",
            "sheet_countersink_clearances",
            "sheet_feature_to_bend",
            "sheet_laser_hole_min",
            "sheet_router_hole_min",
            "sheet_thickness_in_range",
            "sheet_waterjet_hole_min",
        ]
    );
}

#[test]
fn mold_pack_passes_compliant_design_and_catches_violations() {
    let good = r#"part wall {
  in material: text
  in thickness: length
}

part molded_face {
  in vertical: flag
  in draft_deg: number
}

part rib {
  in thickness: length
  in wall_t: length
}

part boss {
  in wall_t: length
  in parent_wall_t: length
}

part shell {
  abs_w = wall { material = "ABS", thickness = 2.0 mm }
  nylon_w = wall { material = "Nylon", thickness = 1.5 mm }
  pc_w = wall { material = "PC", thickness = 2.5 mm }
  side = molded_face { vertical = true, draft_deg = 2.0 }
  stiff = rib { thickness = 1.0 mm, wall_t = 2.0 mm }
  standoff = boss { wall_t = 1.0 mm, parent_wall_t = 2.0 mm }
}
"#;
    let (code, report) = verify("mold_good", good, "std/dfm_mold.arql");
    assert_eq!(code, 0, "{report}");
    assert_eq!(rule_count(&report), 6, "{report}");
    assert!(failed_rules(&report).is_empty(), "{report}");

    let bad = r#"part wall {
  in material: text
  in thickness: length
}

part molded_face {
  in vertical: flag
  in draft_deg: number
}

part rib {
  in thickness: length
  in wall_t: length
}

part boss {
  in wall_t: length
  in parent_wall_t: length
}

part shell {
  abs_w = wall { material = "ABS", thickness = 0.9 mm }
  nylon_w = wall { material = "Nylon", thickness = 3.5 mm }
  pc_w = wall { material = "PC", thickness = 0.8 mm }
  side = molded_face { vertical = true, draft_deg = 0.2 }
  stiff = rib { thickness = 1.6 mm, wall_t = 2.0 mm }
  standoff = boss { wall_t = 0.5 mm, parent_wall_t = 2.0 mm }
}
"#;
    let (code, report) = verify("mold_bad", bad, "std/dfm_mold.arql");
    assert_eq!(code, 1, "{report}");
    let mut failed = failed_rules(&report);
    failed.sort_unstable();
    assert_eq!(
        failed,
        vec![
            "molding_abs_wall_range",
            "molding_boss_wall_ratio",
            "molding_draft_min",
            "molding_nylon_wall_range",
            "molding_pc_wall_range",
            "molding_rib_ratio",
        ]
    );
}

#[test]
fn cast_pack_passes_compliant_design_and_catches_violations() {
    let good = r#"part wall {
  in process: text
  in thickness: length
}

part body {
  side = wall { process = "zinc_die_cast", thickness = 0.8 mm }
}
"#;
    let (code, report) = verify("cast_good", good, "std/dfm_cast.arql");
    assert_eq!(code, 0, "{report}");
    assert_eq!(rule_count(&report), 1, "{report}");
    assert!(failed_rules(&report).is_empty(), "{report}");

    let bad = r#"part wall {
  in process: text
  in thickness: length
}

part body {
  side = wall { process = "zinc_die_cast", thickness = 0.3 mm }
}
"#;
    let (code, report) = verify("cast_bad", bad, "std/dfm_cast.arql");
    assert_eq!(code, 1, "{report}");
    assert_eq!(failed_rules(&report), vec!["zinc_diecast_wall_min"]);
}
