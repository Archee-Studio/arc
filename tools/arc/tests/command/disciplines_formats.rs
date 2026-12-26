use std::fs;
use std::process::Command;

use serde_json::Value;

fn run(args: &[&str]) -> (i32, String, String) {
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(args)
        .output()
        .unwrap();
    let stdout = String::from_utf8(done.stdout).unwrap();
    let stderr = String::from_utf8(done.stderr).unwrap();
    (done.status.code().unwrap(), stdout, stderr)
}

fn write_case(name: &str, content: &str) -> String {
    let folder = crate::place::own(module_path!());
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join(name);
    fs::write(&path, content).unwrap();
    path.to_str().unwrap().to_owned()
}

fn verify_json(name: &str, src: &str) -> (i32, Value) {
    let file = write_case(name, src);
    let (code, stdout, stderr) = run(&["verify", &file, "--json"]);
    let raw = if stdout.trim().is_empty() {
        stderr
    } else {
        stdout
    };
    let parsed: Value = serde_json::from_str(&raw).unwrap_or_else(|err| {
        panic!("{name}: invalid json ({err}): {raw}");
    });
    (code, parsed)
}

#[test]
fn verify_runs_dfa_engine() {
    let src = r#"arc 0.1.0

part dfa_case {
  material = "S235"
  body = block { length = 40 mm, width = 20 mm, height = 10 mm }
  dfa = {
    min_essential_parts = 1,
    min_efficiency = 0.2,
    operations = [{
      id = "base",
      role = "essential",
      count = 1,
      handling_time_s = 1.5,
      insertion_time_s = 2.0,
      symmetry = "axisymmetric",
      tool = "hand",
      insertion_axis = "pos_z",
      keying = "symmetric_ok",
    }],
  }
}
"#;
    let (code, report) = verify_json("dfa_case.arcl", src);
    assert_eq!(code, 0, "{report}");
    let findings = report["dfa"]["findings"].as_array().unwrap();
    assert!(
        findings.iter().any(|f| f["check"] == "dfa.efficiency"),
        "{report}"
    );
}

#[test]
fn verify_runs_bom_engine() {
    let src = r#"arc 0.1.0

part bom_case {
  material = "S235"
  body = block { length = 40 mm, width = 20 mm, height = 10 mm }
  bom = {
    mass_budget_kg = 5,
    cost_budget_usd = 100,
    max_lead_time_days = 14,
    allow_single_source = false,
    items = [{
      part_code = "P-100",
      revision = "A",
      description = "plate",
      quantity = 2,
      unit_mass_kg = 1.0,
      unit_cost_usd = 12.5,
      lead_time_days = 7,
      supply = "buy",
      supplier_count = 2,
      material = "S235",
    }],
  }
}
"#;
    let (code, report) = verify_json("bom_case.arcl", src);
    assert_eq!(code, 0, "{report}");
    let findings = report["bom"]["findings"].as_array().unwrap();
    let mass = findings
        .iter()
        .find(|f| f["check"] == "mass_budget_kg")
        .unwrap();
    assert_eq!(mass["value"].as_f64().unwrap(), 2.0);
}

#[test]
fn verify_runs_eco_engine() {
    let src = r#"arc 0.1.0

part eco_case {
  material = "S235"
  body = block { length = 40 mm, width = 20 mm, height = 10 mm }
  eco = {
    require_approved = true,
    record = {
      eco_id = "ECO-1",
      from_rev = "A",
      to_rev = "B",
      title = "Clarify note",
      reason = "shop clarity",
      changes = [{
        target_path = "eco_case",
        kind = "documentation",
        summary = "update callout",
        mass_delta_kg = 0,
        cost_delta_usd = 0,
        affected_docs = 1,
        interchangeability = "drop_in",
      }],
      approvals = [{
        role = "documentation",
        reviewer = "reviewer-1",
        decision = "approved",
      }],
    },
  }
}
"#;
    let (code, report) = verify_json("eco_case.arcl", src);
    assert_eq!(code, 0, "{report}");
    let findings = report["eco"]["findings"].as_array().unwrap();
    let gate = findings.iter().find(|f| f["check"] == "eco_gate").unwrap();
    assert_eq!(gate["value"].as_f64().unwrap(), 0.0);
}

#[test]
fn verify_runs_aec_engine() {
    let src = r#"arc 0.1.0

part aec_case {
  material = "S235"
  body = block { length = 40 mm, width = 20 mm, height = 10 mm }
  aec = {
    loads = {
      dead_kn = 10,
      live_kn = 20,
      wind_kn = 5,
      seismic_kn = 2,
      capacity_kn = 60,
    },
  }
}
"#;
    let (code, report) = verify_json("aec_case.arcl", src);
    assert_eq!(code, 0, "{report}");
    let findings = report["aec"]["findings"].as_array().unwrap();
    let env = findings
        .iter()
        .find(|f| f["check"] == "load_envelope")
        .unwrap();
    assert_eq!(env["value"].as_f64().unwrap(), 44.0);
}

#[test]
fn verify_runs_bim_engine() {
    let src = r#"arc 0.1.0

part bim_case {
  material = "S235"
  body = block { length = 40 mm, width = 20 mm, height = 10 mm }
  bim = {
    clearance_m = 0,
    target_lod = 200,
    max_clashes = 0,
    model = {
      project_guid = "1000000000000000000001",
      project_name = "proj",
      site_guid = "1000000000000000000002",
      site_name = "site",
      building_guid = "1000000000000000000003",
      building_name = "bldg",
      storeys = [{
        guid = "1000000000000000000004",
        name = "L1",
        elevation_m = 0,
      }],
      elements = [{
        guid = "1000000000000000000005",
        name = "slab",
        ifc_class = "IfcSlab",
        layer = "structure",
        lod = 300,
        storey = "L1",
        bbox = [0, 0, 0, 1000, 1000, 200],
        volume_m3 = 0.2,
        area_m2 = 1.0,
      }],
    },
  }
}
"#;
    let (code, report) = verify_json("bim_case.arcl", src);
    assert_eq!(code, 0, "{report}");
    let findings = report["bim"]["findings"].as_array().unwrap();
    assert!(
        findings.iter().any(|f| f["check"] == "bim_hierarchy"),
        "{report}"
    );
    assert!(findings.iter().any(|f| f["check"] == "bim_lod"), "{report}");
}

#[test]
fn read_says_what_a_mesh_holds() {
    let msh = "\
$MeshFormat
4.1 0 8
$EndMeshFormat
$Nodes
1 4 1 4
3 1 0 4
1
2
3
4
0 0 0
1 0 0
0 1 0
0 0 1
$EndNodes
$Elements
1 1 1 1
3 1 4 1
1 1 2 3 4
$EndElements
";
    let file = write_case("tet.msh", msh);
    let (code, stdout, stderr) = run(&["read", &file]);
    assert_eq!(code, 0, "stdout={stdout} stderr={stderr}");
    assert!(
        stdout.contains("Gmsh mesh, version 4.1")
            && stdout.contains("elements: 1 (1 4-node tetrahedron)"),
        "{stdout}"
    );

    let (jcode, jout, jerr) = run(&["read", &file, "--json"]);
    assert_eq!(jcode, 0, "stdout={jout} stderr={jerr}");
    let parsed: Value = serde_json::from_str(&jout).expect(&jout);
    assert_eq!(parsed["nodes"], 4);
    assert_eq!(parsed["elements"]["4-node tetrahedron"], 1);
}

#[test]
fn read_points_from_a_closed_format_to_step() {
    let (code, _, stderr) = run(&["read", "bracket.sldprt"]);
    assert_eq!(code, 2, "{stderr}");
    assert!(stderr.contains("save it as STEP"), "{stderr}");
}
