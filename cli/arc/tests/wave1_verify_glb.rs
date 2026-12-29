use arc_cli::{EXIT_FAIL, EXIT_OK, run_cli};
use arc_cad::mcad::{GLB_CHUNK_HEADER_SIZE, GLB_CHUNK_JSON, GLB_HEADER_SIZE, validate_glb};
use arc_sys::fs::{Fs, MemFs};

fn args(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

fn glb_json_chunk(bytes: &[u8]) -> String {
    let len_bytes: [u8; 4] = bytes
        .get(GLB_HEADER_SIZE..GLB_HEADER_SIZE + 4)
        .and_then(|s| s.try_into().ok())
        .unwrap_or([0, 0, 0, 0]);
    let chunk_type_bytes: [u8; 4] = bytes
        .get(GLB_HEADER_SIZE + 4..GLB_HEADER_SIZE + GLB_CHUNK_HEADER_SIZE)
        .and_then(|s| s.try_into().ok())
        .unwrap_or([0, 0, 0, 0]);
    let chunk_len = u32::from_le_bytes(len_bytes);
    let chunk_type = u32::from_le_bytes(chunk_type_bytes);
    assert_eq!(chunk_type, GLB_CHUNK_JSON);
    let start = GLB_HEADER_SIZE + GLB_CHUNK_HEADER_SIZE;
    let end = start.saturating_add(usize::try_from(chunk_len).unwrap_or(0));
    String::from_utf8_lossy(bytes.get(start..end).unwrap_or(&[])).into_owned()
}

const CRANK_ROD_PISTON_CLASH: &str = r#"arcl 0.1.0

pub part SliderCrank() {
    let crank_radius = 45 mm
    let rod_length = 150 mm
    let block_body = extrude(profile: [[100, 60], [170, 60], [170, 120], [100, 120]] mm, height: 60 mm, material: "GX15", finish: "cast")
    let crank_body = revolve(profile: [[0, 0], [45, 0], [45, 24], [0, 24]] mm, axis: [0, 0, 1], angle: 360 deg, material: "C45", finish: "machined")
    let piston_body = revolve(profile: [[0, 0], [20, 0], [20, 40], [0, 40]] mm, axis: [0, 1, 0], angle: 360 deg, at: [135, 0, 30] mm, material: "C45", finish: "ground")
    join crank on block#main_journal {
        kind = "revolute"
        axis = [0, 0, 1]
        range = [0 deg, 360 deg]
        torque_limit = 180 Nm
    }
    join rod on crank#pin_journal {
        kind = "revolute"
        axis = [0, 0, 1]
        range = [-30 deg, 30 deg]
    }
    join piston on block#bore {
        kind = "prismatic"
        axis = [0, 1, 0]
        range = [0, 90] mm
    }
    invariant true, "valid"
}
"#;

const CLEAR_BRACKET: &str = r#"arcl 0.1.0

pub part Bracket() {
    let base_body = extrude(profile: [[0, 0], [120, 0], [120, 40], [0, 40]] mm, height: 20 mm, material: "Al6061-T6", finish: "anodized")
    invariant true, "valid"
}
"#;

const MINIMAL_PART: &str = r#"arcl 0.1.0

pub part MinimalValve(p: Pressure = 10 MPa given "spec") {
    invariant p > 0 MPa, "positive"
}
"#;

#[test]
fn build_emit_glb_contains_pbr_materials_clips_and_extras() {
    let mut fs = MemFs::new();
    fs.write_atomic("crank.arcl", CRANK_ROD_PISTON_CLASH.as_bytes())
        .unwrap_or(());

    let out = run_cli(
        &args(&["build", "crank.arcl", "--emit", "glb", "-o", "out"]),
        &mut fs,
    );
    assert_eq!(out.exit_code, EXIT_OK, "stderr: {}", out.stderr);
    let glb_bytes = fs.read("out/crank.glb").unwrap_or_default();
    let summary = validate_glb(&glb_bytes);
    assert!(summary.is_ok(), "invalid GLB: {summary:?}");

    let json = glb_json_chunk(&glb_bytes);
    assert!(json.contains("\"pbrMetallicRoughness\""), "{json}");
    assert!(json.contains("\"GX15\""), "{json}");
    assert!(json.contains("\"C45\""), "{json}");
    assert!(json.contains("\"as_cast\""), "{json}");
    assert!(json.contains("\"machined\""), "{json}");
    assert!(json.contains("\"name\":\"motion\""), "{json}");
    assert!(json.contains("\"name\":\"explode\""), "{json}");
    assert!(json.contains("\"topo_id\":"), "{json}");
    assert!(json.contains("\"source_file\":\"crank.arcl\""), "{json}");
    assert!(json.contains("\"source_line\":"), "{json}");
}

#[test]
fn build_emit_glb_fallback_on_minimal_part() {
    let mut fs = MemFs::new();
    fs.write_atomic("valve.arcl", MINIMAL_PART.as_bytes())
        .unwrap_or(());

    let out = run_cli(
        &args(&["build", "valve.arcl", "--emit", "glb", "-o", "out"]),
        &mut fs,
    );
    assert_eq!(out.exit_code, EXIT_OK, "stderr: {}", out.stderr);
    let glb_bytes = fs.read("out/valve.glb").unwrap_or_default();
    assert!(validate_glb(&glb_bytes).is_ok());

    let json = glb_json_chunk(&glb_bytes);
    assert!(json.contains("\"pbrMetallicRoughness\""), "{json}");
    assert!(json.contains("\"name\":\"explode\""), "{json}");
    assert!(json.contains("\"name\":\"motion\""), "{json}");
    assert!(json.contains("\"topo_id\":"), "{json}");
    assert!(json.contains("\"source_file\":\"valve.arcl\""), "{json}");
}

#[test]
fn verify_detects_swept_motion_clash_and_reports_exact_angle() {
    let mut fs = MemFs::new();
    fs.write_atomic("crank.arcl", CRANK_ROD_PISTON_CLASH.as_bytes())
        .unwrap_or(());

    let human = run_cli(&args(&["verify", "crank.arcl", "--steps", "37"]), &mut fs);
    assert_eq!(human.exit_code, EXIT_FAIL, "stdout: {}", human.stdout);
    assert!(human.stdout.contains("clash: 0 interference(s)"), "{}", human.stdout);
    assert!(human.stdout.contains("MOTION_CLASH"), "{}", human.stdout);
    assert!(human.stdout.contains("deg"), "{}", human.stdout);
    assert!(human.stdout.contains("piston_body"), "{}", human.stdout);
    assert!(human.stdout.contains("block_body"), "{}", human.stdout);
    assert!(
        human.stdout.contains("with 64 directions"),
        "{}",
        human.stdout
    );

    let json = run_cli(
        &args(&["verify", "crank.arcl", "--steps", "37", "--json"]),
        &mut fs,
    );
    assert_eq!(json.exit_code, EXIT_FAIL, "stdout: {}", json.stdout);
    assert!(json.stdout.contains("\"clashes\":[]"), "{}", json.stdout);
    assert!(json.stdout.contains("\"angle_deg\":"), "{}", json.stdout);
    assert!(json.stdout.contains("\"disclosure\":"), "{}", json.stdout);
    assert!(json.stdout.contains("64 directions"), "{}", json.stdout);
}

#[test]
fn verify_fea_prints_metrics_and_honest_not_checked_list() {
    let mut fs = MemFs::new();
    fs.write_atomic("bracket.arcl", CLEAR_BRACKET.as_bytes())
        .unwrap_or(());

    let human = run_cli(&args(&["verify", "bracket.arcl", "--fea"]), &mut fs);
    assert!(human.stdout.contains("arc-c3d4"), "{}", human.stdout);
    assert!(human.stdout.contains("peak_von_mises="), "{}", human.stdout);
    assert!(human.stdout.contains("MPa"), "{}", human.stdout);
    assert!(human.stdout.contains("deflection="), "{}", human.stdout);
    assert!(human.stdout.contains("safety_factor="), "{}", human.stdout);
    assert!(human.stdout.contains("not_checked:"), "{}", human.stdout);
    assert!(human.stdout.contains("fatigue"), "{}", human.stdout);
    assert!(human.stdout.contains("thermal"), "{}", human.stdout);
    assert!(human.stdout.contains("buckling"), "{}", human.stdout);
    assert!(human.stdout.contains("post-yield plasticity"), "{}", human.stdout);
    assert!(human.stdout.contains("nonlinear contact"), "{}", human.stdout);

    let json = run_cli(
        &args(&["verify", "bracket.arcl", "--fea", "--json"]),
        &mut fs,
    );
    assert!(json.stdout.contains("\"peak_von_mises_mpa\":"), "{}", json.stdout);
    assert!(json.stdout.contains("\"deflection_mm\":"), "{}", json.stdout);
    assert!(json.stdout.contains("\"safety_factor\":"), "{}", json.stdout);
    assert!(json.stdout.contains("\"not_checked\":["), "{}", json.stdout);
}

#[test]
fn verify_reports_not_run_for_model_without_solids() {
    let mut fs = MemFs::new();
    fs.write_atomic("valve.arcl", MINIMAL_PART.as_bytes())
        .unwrap_or(());

    let human = run_cli(&args(&["verify", "valve.arcl"]), &mut fs);
    assert_eq!(human.exit_code, EXIT_OK, "stderr: {}", human.stderr);
    assert!(human.stdout.contains("clash: not run"), "{}", human.stdout);
    assert!(human.stdout.contains("motion: not run"), "{}", human.stdout);
    assert!(
        human.stdout.contains("assembly_order: not run"),
        "{}",
        human.stdout
    );
    assert!(human.stdout.contains("fea: not run"), "{}", human.stdout);
}
