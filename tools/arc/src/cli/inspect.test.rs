use std::f64::consts::TAU;
use std::path::{Path, PathBuf};

use arc_mesh::{FINE, brep, step as export_step, whole};
use arc_solid::{Body, Leaf, Outline, Pose, Shape, V3};

use super::ascii::render as render_ascii;
use super::mating::render as render_mating;
use super::step::{
    is_step, run_ascii, run_bounds, run_clash, run_markdown, run_mating, run_summary,
};
use super::{Args, Output, View, bounds_rows, run};
use crate::folder::find;

fn example(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/parts")
        .join(name);
    path.to_string_lossy().into_owned()
}

fn rod(radius: f64, length: f64) -> Shape {
    Shape::Turn {
        outline: Outline::polygon(&[(0.0, 0.0), (length, 0.0), (length, radius), (0.0, radius)]),
        sweep: TAU,
    }
}

fn box_body(path: &str, min: [f64; 3], size: [f64; 3]) -> Body {
    let outline = Outline::polygon(&[
        (min[1], min[2]),
        (min[1] + size[1], min[2]),
        (min[1] + size[1], min[2] + size[2]),
        (min[1], min[2] + size[2]),
    ]);
    let shape = Shape::Extrude {
        outline,
        length: size[0],
    };
    Body {
        path: path.to_owned(),
        leaves: vec![Leaf::new(
            path,
            shape,
            Pose::shift(V3::new(min[0], 0.0, 0.0)),
        )],
    }
}

fn drilled_block(path: &str, shift: V3) -> Body {
    let square = [(-10.0, -10.0), (10.0, -10.0), (10.0, 10.0), (-10.0, 10.0)];
    let block = Shape::Extrude {
        outline: Outline::polygon(&square),
        length: 30.0,
    };
    let drill = Pose::new(V3::new(15.0, 0.0, -20.0) + shift, V3::Z, V3::X);
    Body {
        path: path.to_owned(),
        leaves: vec![
            Leaf::new("plate", block, Pose::shift(shift)),
            Leaf::new("bore", rod(4.0, 40.0), drill).hole(),
        ],
    }
}

fn write_step(dir: &Path, name: &str, bodies: &[Body]) -> String {
    let parts: Vec<(String, _)> = bodies
        .iter()
        .map(|b| (b.path.clone(), brep(&whole(b, FINE).unwrap())))
        .collect();
    let bytes = export_step(name, &parts).unwrap();
    let file = dir.join(name);
    std::fs::write(&file, bytes).unwrap();
    file.to_string_lossy().into_owned()
}

fn default_args(file: String) -> Args {
    Args {
        file,
        ascii: None,
        bounds: false,
        mating: false,
        crops: false,
        risk_zones: false,
        sheet_fit: false,
        fast_check: false,
        md: false,
        clash: None,
        allowance: 0.05,
        json: false,
    }
}

#[test]
fn inspect_bounds_and_ascii_and_mating_on_bracket() {
    let (design, bodies) = find::build(&example("bracket.arcl"), None).unwrap();
    let rows = bounds_rows(&design, &bodies);
    assert!(!rows.is_empty());
    assert!(rows[0].size_mm[0] > 0.0);

    let (ascii, ok) = render_ascii(&design, &bodies, View::Front, Output::Text).unwrap();
    assert!(ok);
    assert!(ascii.contains("view: front (X horiz, Z vert)"), "{ascii}");
    assert!(ascii.contains("A ="), "{ascii}");

    let (ascii_top, _) = render_ascii(&design, &bodies, View::Top, Output::Text).unwrap();
    assert!(
        ascii_top.contains("view: top (X horiz, Y vert)"),
        "{ascii_top}"
    );

    let (mating, ok) = render_mating(&design, &bodies, Output::Json).unwrap();
    assert!(ok);
    let parsed: serde_json::Value = serde_json::from_str(&mating).unwrap();
    assert!(parsed.is_array());
}

#[test]
fn inspect_mating_detects_contact_and_clearance() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("pair.arcl");
    std::fs::write(
        &file,
        "arc 0.1.0\npart pair {\n  a = block { length = 20 mm, width = 20 mm, height = 20 mm }\n  b = block { length = 20 mm, width = 20 mm, height = 20 mm }\n  c = block { length = 20 mm, width = 20 mm, height = 20 mm }\n  join b on a.end { centred = true }\n  join c on b.end { centred = true, lift = 5 mm }\n}\n",
    )
    .unwrap();
    let (design, bodies) = find::build(&file.to_string_lossy(), None).unwrap();
    let (text, ok) = render_mating(&design, &bodies, Output::Text).unwrap();
    assert!(ok);
    assert!(text.contains("contact"), "{text}");
    assert!(text.contains("clearance 5.00 mm"), "{text}");
}

#[test]
fn inspect_step_summary_bounds_markdown_ascii_and_mating() {
    assert!(is_step("part.step"));
    assert!(is_step("VENDOR.STP"));
    assert!(!is_step("part.arcl"));

    let tmp = tempfile::tempdir().unwrap();
    let file = write_step(
        tmp.path(),
        "bracket.step",
        &[drilled_block("bracket", V3::default())],
    );

    let (text, ok) = run_summary(&file, Output::Text).unwrap();
    assert!(ok);
    assert!(text.contains("solids: 1"), "{text}");
    assert!(text.contains("6 planes, 1 cylinders"), "{text}");
    assert!(text.contains("dia 8.000 mm"), "{text}");
    assert!(text.contains("30.000 x 20.000 x 20.000 mm"), "{text}");

    let (json_text, ok) = run_summary(&file, Output::Json).unwrap();
    assert!(ok);
    let parsed: serde_json::Value = serde_json::from_str(&json_text).unwrap();
    assert_eq!(parsed["format"], "step");
    assert_eq!(parsed["face_counts"]["total"], 7);
    assert_eq!(parsed["face_counts"]["planes"], 6);
    assert_eq!(parsed["face_counts"]["cylinders"], 1);
    assert_eq!(parsed["bbox_volume_mm3"], 12000.0);
    assert!((parsed["cylinders"][0]["diameter_mm"].as_f64().unwrap() - 8.0).abs() < 1e-2);

    let (bounds_json, ok) = run_bounds(&file, Output::Json).unwrap();
    assert!(ok);
    let rows: serde_json::Value = serde_json::from_str(&bounds_json).unwrap();
    assert_eq!(rows[0]["name"], "bracket");
    assert_eq!(rows[0]["size_mm"], serde_json::json!([30.0, 20.0, 20.0]));

    let (md, ok) = run_markdown(&file).unwrap();
    assert!(ok);
    assert!(md.contains("# bracket.step"), "{md}");
    assert!(md.contains("diameter `8.000 mm`"), "{md}");

    let (ascii_text, ok) = run_ascii(&file, View::Front, Output::Text).unwrap();
    assert!(ok);
    assert!(
        ascii_text.contains("view: front (X horiz, Z vert)"),
        "{ascii_text}"
    );
    assert!(ascii_text.contains("A = bracket"), "{ascii_text}");
}

#[test]
fn inspect_step_mating_detects_contact_and_clearance() {
    let tmp = tempfile::tempdir().unwrap();
    let assy = write_step(
        tmp.path(),
        "pair.stp",
        &[
            box_body("left", [0.0, 0.0, 0.0], [20.0, 20.0, 20.0]),
            box_body("right", [20.0, 0.0, 0.0], [20.0, 20.0, 20.0]),
            box_body("cap", [45.0, 0.0, 0.0], [10.0, 20.0, 20.0]),
        ],
    );
    let (mating_text, ok) = run_mating(&assy, Output::Text).unwrap();
    assert!(ok);
    assert!(mating_text.contains("contact"), "{mating_text}");
    assert!(mating_text.contains("clearance 5.00 mm"), "{mating_text}");
}

#[test]
fn inspect_step_parses_vendor_inch_step() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("vendor.stp");
    std::fs::write(
        &file,
        "ISO-10303-21;\nHEADER;\nFILE_SCHEMA(('CONFIG_CONTROL_DESIGN'));\nENDSEC;\nDATA;\n#1 = (LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT($,.METRE.) CONVERSION_BASED_UNIT('INCH',#2));\n#3 = PRODUCT('VENDOR_PLATE','plate','',(#4));\n#10 = CARTESIAN_POINT('',(0.0, 0.0, 0.0));\n#11 = CARTESIAN_POINT('',(2.0, 1.0, 0.5));\n#12 = DIRECTION('',(0.0, 0.0, 1.0));\n#13 = DIRECTION('',(1.0, 0.0, 0.0));\n#14 = AXIS2_PLACEMENT_3D('',#10,#12,#13);\n#15 = PLANE('',#14);\n#16 = VERTEX_POINT('',#10);\n#17 = VERTEX_POINT('',#11);\n#18 = ADVANCED_FACE('TOP_FACE',(),#15,.T.);\nENDSEC;\nEND-ISO-10303-21;\n",
    )
    .unwrap();
    let (json_text, ok) = run(Args {
        json: true,
        ..default_args(file.to_string_lossy().into_owned())
    })
    .unwrap();
    assert!(ok);
    let parsed: serde_json::Value = serde_json::from_str(&json_text).unwrap();
    assert_eq!(parsed["schema"], "CONFIG_CONTROL_DESIGN");
    assert!((parsed["unit_scale_mm"].as_f64().unwrap() - 25.4).abs() < 1e-3);
    assert_eq!(parsed["products"], serde_json::json!(["VENDOR_PLATE"]));
    assert!((parsed["size_mm"][0].as_f64().unwrap() - 50.8).abs() < 1e-2);
}

#[test]
fn inspect_step_clash_step_vs_step_and_step_vs_arc() {
    let tmp = tempfile::tempdir().unwrap();
    let step_a = write_step(
        tmp.path(),
        "a.step",
        &[box_body("block_a", [0.0, 0.0, 0.0], [20.0, 20.0, 20.0])],
    );
    let step_hit = write_step(
        tmp.path(),
        "hit.step",
        &[box_body("block_b", [10.0, 5.0, 5.0], [20.0, 20.0, 20.0])],
    );
    let step_clear = write_step(
        tmp.path(),
        "clear.step",
        &[box_body("block_c", [40.0, 0.0, 0.0], [20.0, 20.0, 20.0])],
    );

    let (hit_json, ok) = run_clash(&step_a, &step_hit, 0.05, Output::Json).unwrap();
    assert!(!ok);
    let parsed: serde_json::Value = serde_json::from_str(&hit_json).unwrap();
    assert_eq!(parsed["clash_count"], 1);
    assert_eq!(parsed["clashes"][0]["step_part"], "block_a");
    assert_eq!(parsed["clashes"][0]["body_path"], "block_b");

    let (clear_text, ok) = run_clash(&step_a, &step_clear, 0.05, Output::Text).unwrap();
    assert!(ok);
    assert!(clear_text.contains("clash: none"), "{clear_text}");

    let arcl_file = tmp.path().join("plate.arcl");
    std::fs::write(
        &arcl_file,
        "arc 0.1.0\npart plate {\n  body = block { length = 20 mm, width = 20 mm, height = 20 mm }\n}\n",
    )
    .unwrap();
    let arcl = arcl_file.to_string_lossy().into_owned();

    let (sa_text, ok) = run(Args {
        clash: Some(arcl.clone()),
        ..default_args(step_a.clone())
    })
    .unwrap();
    assert!(!ok);
    assert!(sa_text.contains("1 hit(s)"), "{sa_text}");

    let (as_text, ok) = run(Args {
        clash: Some(step_a.clone()),
        ..default_args(arcl.clone())
    })
    .unwrap();
    assert!(!ok);
    assert!(as_text.contains("1 hit(s)"), "{as_text}");

    let (_, ok) = run_clash(&arcl, &step_clear, 0.05, Output::Text).unwrap();
    assert!(ok);

    let err = run_clash(&arcl, &arcl, 0.05, Output::Text).unwrap_err();
    assert!(err.contains(".step or .stp"), "{err}");

    let err = run_clash(&step_a, &step_hit, -1.0, Output::Text).unwrap_err();
    assert!(err.contains("non-negative"), "{err}");
}

#[test]
fn inspect_step_rejects_unsupported_flags_and_bad_payload() {
    let tmp = tempfile::tempdir().unwrap();
    let bad = tmp.path().join("bad.step");
    std::fs::write(&bad, b"%PDF-1.7\n").unwrap();
    let bad_path = bad.to_string_lossy().into_owned();

    let err = run_summary(&bad_path, Output::Text).unwrap_err();
    assert!(err.contains("ISO-10303-21"), "{err}");

    let err = run(Args {
        crops: true,
        ..default_args(bad_path)
    })
    .unwrap_err();
    assert!(err.contains("--crops requires an .arcl file"), "{err}");

    let err = run(Args {
        md: true,
        ..default_args(example("bracket.arcl"))
    })
    .unwrap_err();
    assert!(err.contains("--md requires a .step or .stp file"), "{err}");
}
