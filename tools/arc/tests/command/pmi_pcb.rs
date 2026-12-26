use std::fs;
use std::process::Command;

use arc_mesh::{AP242_SCHEMA, parse_step_pmi, verify_step_bytes};
use serde_json::Value;

fn run_arc(args: &[&str]) -> (i32, String, String) {
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(args)
        .output()
        .unwrap();
    let stdout = String::from_utf8(done.stdout).unwrap();
    let stderr = String::from_utf8(done.stderr).unwrap();
    (done.status.code().unwrap(), stdout, stderr)
}

#[test]
fn ap242_render_parse_roundtrip_and_pmi_diff_cli() {
    let dir = tempfile::tempdir().unwrap();
    let v1_arcl = dir.path().join("collar_v1.arcl");
    let v2_arcl = dir.path().join("collar_v2.arcl");
    let v1_step = dir.path().join("collar_v1.step");
    let v2_step = dir.path().join("collar_v2.step");

    fs::write(
        &v1_arcl,
        r#"arc 0.1.0

part collar {
  in bore_d = 25 mm @ H7
  material = "S235"
  body = tube { d = 40 mm, bore = bore_d, length = 30 mm }
  cad = {
    roughness = "Ra 1.6",
    marks = [
      { face = "body.start", datum = "A" },
      { face = "body.side", tolerance = "perpendicularity", value = 0.05 mm, to = "A", material = "most" },
      { face = "body.side", ra = 1.6 }
    ]
  }
}
"#,
    )
    .unwrap();

    fs::write(
        &v2_arcl,
        r#"arc 0.1.0

part collar {
  in bore_d = 25 mm @ H6
  material = "S235"
  body = tube { d = 40 mm, bore = bore_d, length = 30 mm }
  cad = {
    roughness = "Ra 0.8",
    marks = [
      { face = "body.end", datum = "A" },
      { face = "body.side", tolerance = "perpendicularity", value = 0.02 mm, to = "A", material = "most" },
      { face = "body.side", ra = 0.8 }
    ]
  }
}
"#,
    )
    .unwrap();

    let (code, out, err) = run_arc(&[
        "render",
        v1_arcl.to_str().unwrap(),
        "--format",
        "step",
        "--pmi",
        "-o",
        v1_step.to_str().unwrap(),
    ]);
    assert_eq!(code, 0, "v1 render failed: {out}\n{err}");
    let (code, out, err) = run_arc(&[
        "render",
        v2_arcl.to_str().unwrap(),
        "--to",
        "step",
        "--pmi",
        "-o",
        v2_step.to_str().unwrap(),
    ]);
    assert_eq!(code, 0, "v2 render failed: {out}\n{err}");

    let bytes1 = fs::read(&v1_step).unwrap();
    let bytes2 = fs::read(&v2_step).unwrap();
    assert!(verify_step_bytes(&bytes1).passed);
    assert!(verify_step_bytes(&bytes2).passed);

    let text1 = String::from_utf8(bytes1).unwrap();
    assert!(text1.contains(AP242_SCHEMA));
    let pmi1 = parse_step_pmi(&text1);
    assert_eq!(pmi1.datums.len(), 1);
    assert_eq!(pmi1.tolerances.len(), 1);
    assert!(!pmi1.fits.is_empty());
    assert!(!pmi1.finishes.is_empty());

    let (code, diff_txt, err) = run_arc(&[
        "diff",
        v1_step.to_str().unwrap(),
        v2_step.to_str().unwrap(),
        "--pmi",
    ]);
    assert_eq!(code, 0, "{diff_txt}\n{err}");
    assert!(diff_txt.contains("BREAKING"), "{diff_txt}");
    assert!(diff_txt.contains("tightened"), "{diff_txt}");
    assert!(diff_txt.contains("datum_shifted"), "{diff_txt}");
    assert!(diff_txt.contains("finish_changed"), "{diff_txt}");

    let (code, diff_json, err) = run_arc(&[
        "diff",
        v1_arcl.to_str().unwrap(),
        v2_arcl.to_str().unwrap(),
        "--pmi",
        "--json",
    ]);
    assert_eq!(code, 0, "{diff_json}\n{err}");
    let parsed: Value = serde_json::from_str(&diff_json).unwrap();
    assert_eq!(parsed["breaking"], true);
    assert!(parsed["tightened"].as_u64().unwrap() >= 2);
    assert!(parsed["datum_shifted"].as_u64().unwrap() >= 1);
}

#[test]
fn verify_executes_mbd_and_eda_discipline_engines() {
    let dir = tempfile::tempdir().unwrap();
    let mbd_file = dir.path().join("linkage.arcl");
    fs::write(
        &mbd_file,
        r#"arc 0.1.0

part linkage {
  material = "S235"
  body = block { length = 60 mm, width = 20 mm, height = 10 mm }
  mbd = {
    mobility = {
      space = "planar",
      links = 4,
      joints = ["revolute", "revolute", "revolute", "revolute"],
      expected_dof = 1
    }
  }
}
"#,
    )
    .unwrap();
    let (code, out, err) = run_arc(&["verify", mbd_file.to_str().unwrap(), "--json"]);
    assert_eq!(code, 0, "mbd verify failed: {out}\n{err}");
    let report: Value = serde_json::from_str(&out).unwrap();
    assert!(report["mbd"]["findings"].as_array().unwrap().len() == 1);
    assert_eq!(report["mbd"]["findings"][0]["pass"], true);

    let eda_bad = dir.path().join("bad_eda.arcl");
    fs::write(
        &eda_bad,
        r#"arc 0.1.0

part tight_box {
  material = "Al6061"
  body = block { length = 40 mm, width = 30 mm, height = 10 mm }
  eda = {
    board = {
      width_mm = 80 mm,
      height_mm = 50 mm,
      thickness_mm = 1.6 mm
    },
    enclosure = {
      inner_min_mm = [0 mm, 0 mm, 0 mm],
      inner_max_mm = [80 mm, 50 mm, 2 mm],
      min_clearance_mm = 2.0 mm
    }
  }
}
"#,
    )
    .unwrap();
    let (code, out, err) = run_arc(&["verify", eda_bad.to_str().unwrap()]);
    assert_eq!(
        code, 1,
        "expected tight eda clearance to fail: {out}\n{err}"
    );
    assert!(out.contains("eda enclosure.clearance"), "{out}\n{err}");
}

#[test]
fn read_kicad_pcb_and_pcb_json_generate_verifiable_enclosures() {
    let dir = tempfile::tempdir().unwrap();
    let kicad_path = dir.path().join("controller.kicad_pcb");
    let json_path = dir.path().join("sensor.pcb.json");
    let enc_kicad = dir.path().join("controller_enclosure.arcl");
    let enc_json = dir.path().join("sensor_enclosure.arcl");

    fs::write(
        &kicad_path,
        r#"(kicad_pcb (version 20221018) (generator pcbnew)
  (general (thickness 1.6))
  (gr_rect (start 0 0) (end 80 50) (layer "Edge.Cuts"))
  (footprint "MountingHole:MountingHole_3.2mm_M3" (layer "F.Cu") (at 5 5)
    (property "Reference" "H1")
    (pad "1" np_thru_hole circle (at 0 0) (size 6.0 6.0) (drill 3.2))
  )
  (footprint "MountingHole:MountingHole_3.2mm_M3" (layer "F.Cu") (at 75 45)
    (property "Reference" "H2")
    (pad "1" np_thru_hole circle (at 0 0) (size 6.0 6.0) (drill 3.2))
  )
  (footprint "Connector_USB:USB_C_Receptacle" (layer "F.Cu") (at 2 25)
    (property "Reference" "J1")
    (property "Value" "USB_C")
    (property "height_mm" "3.5")
    (fp_rect (start -4 -4.5) (end 4 4.5) (layer "F.CrtYd"))
  )
  (footprint "Package_QFP:LQFP-64" (layer "F.Cu") (at 40 25)
    (property "Reference" "U1")
    (property "height_mm" "4.5")
    (property "power_w" "1.2")
    (fp_rect (start -6 -6) (end 6 6) (layer "F.CrtYd"))
  )
)"#,
    )
    .unwrap();

    fs::write(
        &json_path,
        r#"{
  "name": "sensor_node",
  "board": { "width_mm": 60, "height_mm": 40, "thickness_mm": 1.6 },
  "mounting_holes": [
    { "x_mm": 5, "y_mm": 5, "drill_mm": 3.2 },
    { "x_mm": 55, "y_mm": 35, "drill_mm": 3.2 }
  ],
  "ports": [
    { "name": "usb1", "kind": "usb_c", "edge": "west", "offset_mm": 20, "width_mm": 9.2, "height_mm": 3.5 }
  ],
  "keepouts": [
    { "name": "mcu", "x_mm": 30, "y_mm": 20, "width_mm": 12, "height_mm": 12, "z_height_mm": 4.0 }
  ],
  "thermal_zones": [
    { "name": "vrm", "x_mm": 20, "y_mm": 20, "width_mm": 10, "height_mm": 10, "power_w": 1.0, "max_temp_c": 85 }
  ]
}"#,
    )
    .unwrap();

    let (code, spec_json, err) = run_arc(&["read", kicad_path.to_str().unwrap(), "--json"]);
    assert_eq!(code, 0, "{spec_json}\n{err}");
    let spec_val: Value = serde_json::from_str(&spec_json).unwrap();
    assert_eq!(spec_val["width_mm"], 80.0);
    assert_eq!(spec_val["mounting_holes"].as_array().unwrap().len(), 2);

    let (code, out, err) = run_arc(&[
        "read",
        kicad_path.to_str().unwrap(),
        "--out",
        enc_kicad.to_str().unwrap(),
    ]);
    assert_eq!(code, 0, "{out}\n{err}");
    assert!(out.contains("80.00 x 50.00"), "{out}");
    assert!(enc_kicad.is_file());

    let (code, out, err) = run_arc(&[
        "read",
        json_path.to_str().unwrap(),
        "--out",
        enc_json.to_str().unwrap(),
    ]);
    assert_eq!(code, 0, "{out}\n{err}");
    assert!(enc_json.is_file());

    for enc in [&enc_kicad, &enc_json] {
        let (code, vout, verr) = run_arc(&["verify", enc.to_str().unwrap(), "--json"]);
        assert_eq!(
            code,
            0,
            "generated enclosure {} failed verify:\n{vout}\n{verr}\nSOURCE:\n{}",
            enc.display(),
            fs::read_to_string(enc).unwrap()
        );
        let report: Value = serde_json::from_str(&vout).unwrap();
        assert_eq!(report["pass"], true, "{vout}");
        assert!(
            !report["eda"]["findings"].as_array().unwrap().is_empty(),
            "expected eda engine findings in {vout}"
        );
    }
}
