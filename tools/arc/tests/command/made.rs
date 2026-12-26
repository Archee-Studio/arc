use std::fs;
use std::process::Command;

use arc_mesh::verify_threemf_bytes;
use tempfile::tempdir;

fn arc_bin() -> &'static str {
    env!("CARGO_BIN_EXE_arc")
}

fn run_arc(args: &[&str]) -> Result<String, String> {
    let output = Command::new(arc_bin())
        .args(args)
        .output()
        .map_err(|err| format!("spawn arc {args:?}: {err}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    if !output.status.success() {
        return Err(format!(
            "arc {args:?} failed ({}):\nstdout:\n{stdout}\nstderr:\n{stderr}",
            output.status
        ));
    }
    Ok(stdout)
}

#[test]
fn render_writes_a_printable_file_and_a_cutting_program() -> Result<(), String> {
    let dir = tempdir().map_err(|err| err.to_string())?;
    let design = dir.path().join("shaft_part.arcl");
    let src = r#"arc 0.1.0

part shaft_part {
  material = "C45"
  left = cylinder { d = 30 mm, length = 35 mm }
  main = cylinder { d = 48 mm, length = 60 mm }
  join left, main
}
"#;
    fs::write(&design, src).map_err(|err| err.to_string())?;
    let out_3mf = dir.path().join("shaft_part.3mf");
    let out_gcode = dir.path().join("shaft_part.gcode");

    let _text_3mf = run_arc(&[
        "render",
        design.to_string_lossy().as_ref(),
        "--format",
        "3mf",
        "-o",
        out_3mf.to_string_lossy().as_ref(),
    ])?;
    let bytes = fs::read(&out_3mf).map_err(|err| err.to_string())?;
    let proof = verify_threemf_bytes(&bytes).map_err(|err| err.to_string())?;
    if !proof.passed || proof.face_count == 0 {
        return Err(format!("invalid 3mf output: {proof:?}"));
    }

    let _text_nc = run_arc(&[
        "render",
        concat!(env!("CARGO_MANIFEST_DIR"), "/tests/parts/tapped.arcl"),
        "--format",
        "gcode",
        "-o",
        out_gcode.to_string_lossy().as_ref(),
    ])?;
    let gcode = fs::read_to_string(&out_gcode).map_err(|err| err.to_string())?;
    if !gcode.contains("G21") || !gcode.contains("M30") {
        return Err(format!("unexpected gcode output:\n{gcode}"));
    }
    Ok(())
}
