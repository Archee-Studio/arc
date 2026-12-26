use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde::Deserialize;

fn arc_bin() -> &'static str {
    env!("CARGO_BIN_EXE_arc")
}

fn temp_dir(name: &str) -> Result<PathBuf, String> {
    let dir = crate::place::own(module_path!())
        .join("arc_contract")
        .join(name);
    if dir.exists() {
        fs::remove_dir_all(&dir).map_err(|err| format!("clean {}: {err}", dir.display()))?;
    }
    fs::create_dir_all(&dir).map_err(|err| format!("mkdir {}: {err}", dir.display()))?;
    Ok(dir)
}

fn write_file(path: &Path, content: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|err| format!("mkdir {}: {err}", parent.display()))?;
    }
    fs::write(path, content).map_err(|err| format!("write {}: {err}", path.display()))
}

fn run_arc(args: &[&str]) -> Result<Output, String> {
    Command::new(arc_bin())
        .args(args)
        .output()
        .map_err(|err| format!("spawn arc {:?}: {err}", args))
}

#[derive(Debug, Deserialize)]
struct ProblemRow {
    cause: String,
    file: String,
    at: String,
    message: String,
    fix: String,
}

#[derive(Debug, Deserialize)]
struct VerifyJson {
    pass: bool,
    #[serde(default)]
    problems: Vec<ProblemRow>,
}

enum Datum {
    WithA,
    WithoutA,
}

fn sample_project(shaft_d: f64, fit_code: &str, datum: Datum) -> String {
    let marks = match datum {
        Datum::WithA => {
            "{ datum = \"A\", face = \"shaft.side\" }, { datum = \"B\", face = \"shaft.start\" }"
        }
        Datum::WithoutA => "{ datum = \"B\", face = \"shaft.start\" }",
    };
    format!(
        "arc 0.1.0\n\npart drive {{\n  in seat_d = {shaft_d} mm\n  in overall_len = 120 mm\n  shaft = cylinder {{ d = fit(seat_d, \"{fit_code}\"), length = overall_len }}\n  cad = {{ marks = [{marks}] }}\n}}\n"
    )
}

#[test]
fn contract_passes_when_datums_fits_sizes_and_power_match() -> Result<(), String> {
    let dir = temp_dir("pass")?;
    let main = dir.join("design/main.arcl");
    let contract = dir.join("design/contract.json");
    write_file(&main, &sample_project(40.0, "k6", Datum::WithA))?;
    write_file(
        &contract,
        r#"{
  "version": 1,
  "datums": [{ "name": "A", "part": "shaft" }],
  "fits": [{ "part": "shaft", "feature": "d", "diameter_mm": 40.0, "fit": "k6", "tol_mm": 0.02 }],
  "sizes": [{ "name": "overall_len", "target_mm": 120.0, "tol_mm": 0.1, "part": "drive" }],
  "power": [
    { "name": "motor", "power_kw": 10.0 },
    { "name": "shaft_1", "power_kw": 9.6 },
    { "name": "shaft_2", "power_kw": 9.2 }
  ]
}"#,
    )?;
    for args in [
        vec!["verify", "--fast", "--json", main.to_str().unwrap_or("")],
        vec![
            "verify",
            "--only",
            "fail",
            "--json",
            main.to_str().unwrap_or(""),
        ],
        vec!["verify", "--json", dir.to_str().unwrap_or("")],
    ] {
        let out = run_arc(&args)?;
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        if !out.status.success() {
            return Err(format!(
                "expected pass for {args:?}:\nstdout:\n{stdout}\nstderr:\n{stderr}"
            ));
        }
        let parsed: VerifyJson = serde_json::from_str(&stdout)
            .map_err(|err| format!("parse json for {args:?}: {err}\n{stdout}"))?;
        if !parsed.pass {
            return Err(format!("expected pass=true for {args:?}: {parsed:?}"));
        }
    }
    Ok(())
}

#[test]
fn contract_fails_on_drifted_size_missing_datum_wrong_fit_and_reversed_power() -> Result<(), String>
{
    let dir = temp_dir("fail")?;
    let main = dir.join("design/main.arcl");
    let contract = dir.join("design/contract.json");
    write_file(&main, &sample_project(42.0, "m6", Datum::WithoutA))?;
    write_file(
        &contract,
        r#"{
  "version": 1,
  "datums": [{ "name": "A", "part": "shaft" }],
  "fits": [{ "part": "shaft", "feature": "d", "diameter_mm": 40.0, "fit": "k6", "tol_mm": 0.05 }],
  "sizes": [{ "name": "overall_len", "target_mm": 100.0, "tol_mm": 0.1, "part": "drive" }],
  "power": [
    { "name": "input", "power_kw": 9.0 },
    { "name": "output", "power_kw": 9.5 }
  ]
}"#,
    )?;
    for args in [
        vec!["verify", "--fast", "--json", main.to_str().unwrap_or("")],
        vec![
            "verify",
            "--only",
            "fail",
            "--json",
            main.to_str().unwrap_or(""),
        ],
        vec!["verify", "--json", dir.to_str().unwrap_or("")],
    ] {
        let out = run_arc(&args)?;
        let stdout = String::from_utf8_lossy(&out.stdout);
        if out.status.success() {
            return Err(format!("expected failure for {args:?}:\nstdout:\n{stdout}"));
        }
        let parsed: VerifyJson = serde_json::from_str(&stdout)
            .map_err(|err| format!("parse json for {args:?}: {err}\n{stdout}"))?;
        if parsed.pass {
            return Err(format!("expected pass=false for {args:?}"));
        }
        for (needle_at, needle_msg, needle_fix) in [
            ("datum.shaft.A", "missing contract datum `A`", "cad.marks"),
            (
                "fit.shaft.d",
                "expected 40.000 mm k6",
                "fit(40.000 mm, \"k6\")",
            ),
            (
                "size.drive.overall_len",
                "expected 100.000 mm",
                "100.000 mm",
            ),
            (
                "power.input->output",
                "power increases",
                "P_{k+1} = P_k * eta_k",
            ),
        ] {
            let found = parsed.problems.iter().find(|p| p.at == needle_at);
            let Some(row) = found else {
                return Err(format!(
                    "missing problem `{needle_at}` in {args:?}: {:?}",
                    parsed.problems
                ));
            };
            if row.cause != "check" || row.file != "design/contract.json" {
                return Err(format!("unexpected metadata in {row:?}"));
            }
            if !row.message.contains(needle_msg) {
                return Err(format!("expected `{needle_msg}` in `{}`", row.message));
            }
            if !row.fix.contains(needle_fix) {
                return Err(format!("expected `{needle_fix}` in `{}`", row.fix));
            }
        }
    }
    Ok(())
}

#[test]
fn malformed_contract_json_fails_cleanly_without_panic() -> Result<(), String> {
    let dir = temp_dir("malformed")?;
    let main = dir.join("design/main.arcl");
    let contract = dir.join("design/contract.json");
    write_file(&main, &sample_project(40.0, "k6", Datum::WithA))?;
    write_file(&contract, "{ not valid json")?;
    let out = run_arc(&["verify", "--fast", "--json", main.to_str().unwrap_or("")])?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    if out.status.success() {
        return Err(format!("expected failure for malformed json:\n{stdout}"));
    }
    if stderr.contains("panicked") {
        return Err(format!("unexpected panic:\n{stderr}"));
    }
    let parsed: VerifyJson = serde_json::from_str(&stdout)
        .map_err(|err| format!("parse json failed: {err}\nstdout:\n{stdout}\nstderr:\n{stderr}"))?;
    let found = parsed.problems.iter().find(|p| {
        p.file == "design/contract.json" && p.at == "contract" && p.message.contains("malformed")
    });
    let Some(row) = found else {
        return Err(format!(
            "missing malformed contract problem: {:?}",
            parsed.problems
        ));
    };
    for needle in ["diameter_mm", "deliverables", "\"version\":1"] {
        if !row.fix.contains(needle) {
            return Err(format!("expected `{needle}` in fix: {}", row.fix));
        }
    }
    Ok(())
}

#[test]
fn unknown_contract_field_fails_with_schema_example() -> Result<(), String> {
    let cases = [
        (
            "unknown_fit_key",
            r#"{"version":1,"fits":[{"name":"bearing","diameter_mm":40}]}"#,
            "name",
        ),
        ("unknown_top_key", r#"{"version":1,"datum":[]}"#, "datum"),
    ];
    for (name, body, bad_key) in cases {
        let dir = temp_dir(name)?;
        let main = dir.join("design/main.arcl");
        let contract = dir.join("design/contract.json");
        write_file(&main, &sample_project(40.0, "k6", Datum::WithA))?;
        write_file(&contract, body)?;
        let out = run_arc(&["verify", "--fast", "--json", main.to_str().unwrap_or("")])?;
        let stdout = String::from_utf8_lossy(&out.stdout);
        if out.status.success() {
            return Err(format!("{name}: expected failure:\n{stdout}"));
        }
        let parsed: VerifyJson = serde_json::from_str(&stdout)
            .map_err(|err| format!("{name}: parse json failed: {err}\n{stdout}"))?;
        let Some(row) = parsed.problems.iter().find(|p| p.at == "contract") else {
            return Err(format!(
                "{name}: missing contract problem: {:?}",
                parsed.problems
            ));
        };
        if !row.message.contains("unknown field") || !row.message.contains(bad_key) {
            return Err(format!("{name}: unexpected message: {}", row.message));
        }
        for needle in ["diameter_mm", "deliverables", "\"version\":1"] {
            if !row.fix.contains(needle) {
                return Err(format!("{name}: expected `{needle}` in fix: {}", row.fix));
            }
        }
    }
    Ok(())
}

fn dxf_texts(dxf: &str) -> Vec<String> {
    let lines: Vec<&str> = dxf.lines().map(str::trim).collect();
    let mut out = Vec::new();
    let mut entity = "";
    let mut idx = 0;
    while idx + 1 < lines.len() {
        let code = lines[idx];
        let val = lines[idx + 1];
        if code == "0" {
            entity = val;
        } else if matches!(entity, "DIMENSION" | "TEXT" | "MTEXT") && code == "1" && !val.is_empty()
        {
            out.push(val.to_owned());
        }
        idx += 2;
    }
    out
}

#[test]
fn webbed_std_gear_emits_rich_manufacturing_dims_and_verifies_cleanly() -> Result<(), String> {
    let dir = temp_dir("webbed_gear")?;
    let main = dir.join("gear_part.arcl");
    let dxf_out = dir.join("gear_part.dxf");
    let src = concat!(
        "arc 0.1.0\n\n",
        "use std/gear\n\n",
        "part big_wheel {\n",
        "  material = \"C45\"\n",
        "  wheel = webbed_gear {\n",
        "    module = 4 mm\n",
        "    teeth = 60\n",
        "    width = 60 mm\n",
        "    bore = 50 mm\n",
        "    hub_d = 80 mm\n",
        "    hub_length = 72 mm\n",
        "    web = 20 mm\n",
        "    rim_d = 210 mm\n",
        "    holes = 6\n",
        "    hole_d = 24 mm\n",
        "    chamfer = 2 mm\n",
        "  }\n",
        "  cad = {\n",
        "    sheet = \"A3\"\n",
        "    general = \"ISO 2768-mK\"\n",
        "  }\n",
        "}\n",
    );
    write_file(&main, src)?;
    let verify_out = run_arc(&["verify", main.to_str().unwrap_or("")])?;
    if !verify_out.status.success() {
        return Err(format!(
            "verify failed:\nstdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&verify_out.stdout),
            String::from_utf8_lossy(&verify_out.stderr)
        ));
    }
    let render_out = run_arc(&[
        "render",
        main.to_str().unwrap_or(""),
        "--to",
        "dxf",
        "-o",
        dxf_out.to_str().unwrap_or(""),
    ])?;
    if !render_out.status.success() {
        return Err(format!(
            "render failed:\nstdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&render_out.stdout),
            String::from_utf8_lossy(&render_out.stderr)
        ));
    }
    let dxf = fs::read_to_string(&dxf_out).map_err(|err| format!("read dxf: {err}"))?;
    let texts = dxf_texts(&dxf);
    let joined = texts.join(" | ");
    for expected in [
        "%%c248",
        "%%c230",
        "%%c210",
        "%%c145",
        "%%c80",
        "%%c50",
        "4x R4",
        "4x 2 x 45%%d",
        "6x %%c24",
        "7%%d",
    ] {
        if !texts.iter().any(|item| item.contains(expected)) {
            return Err(format!("missing `{expected}` in DXF texts: {joined}"));
        }
    }
    let dxf_verify = run_arc(&["verify", dxf_out.to_str().unwrap_or("")])?;
    let dxf_stdout = String::from_utf8_lossy(&dxf_verify.stdout);
    if !dxf_verify.status.success() || !dxf_stdout.contains("pass: 0 measured, 0 likely") {
        return Err(format!("dxf verify not clean:\n{dxf_stdout}"));
    }
    Ok(())
}

#[test]
fn contract_deliverables_gate_checks_detail_sheets_gdt_and_ra() -> Result<(), String> {
    let dir = temp_dir("deliverables_pass")?;
    let main = dir.join("design/main.arcl");
    let contract = dir.join("design/contract.json");
    write_file(
        &main,
        concat!(
            "arc 0.1.0\n\n",
            "part wheel {\n",
            "  body = cylinder { d = 80 mm, length = 30 mm }\n",
            "  cad = { marks = [\n",
            "    { tolerance = \"run-out\", value = 0.02 mm, to = \"A\", face = \"body.side\" },\n",
            "    { ra = 1.6, machined = true, face = \"body.side\" }\n",
            "  ] }\n",
            "}\n\n",
            "part asm {\n",
            "  large = wheel {}\n",
            "  cad = { sheets = [{ of = \"large\" }] }\n",
            "}\n",
        ),
    )?;
    write_file(
        &contract,
        r#"{
  "version": 1,
  "deliverables": {
    "assembly": true,
    "dossier": true,
    "detail_sheets": [
      { "part": "large", "require_gdt": true, "require_ra": true }
    ]
  }
}"#,
    )?;
    let out = run_arc(&["verify", "--fast", "--json", main.to_str().unwrap_or("")])?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    if !out.status.success() {
        return Err(format!(
            "expected deliverables pass:\nstdout:\n{stdout}\nstderr:\n{stderr}"
        ));
    }
    let parsed: VerifyJson =
        serde_json::from_str(&stdout).map_err(|err| format!("parse json: {err}\n{stdout}"))?;
    if !parsed.pass {
        return Err(format!("expected pass=true: {parsed:?}"));
    }

    let fail_dir = temp_dir("deliverables_fail")?;
    let fail_main = fail_dir.join("design/main.arcl");
    let fail_contract = fail_dir.join("design/contract.json");
    write_file(
        &fail_main,
        concat!(
            "arc 0.1.0\n\n",
            "part wheel {\n",
            "  body = cylinder { d = 80 mm, length = 30 mm }\n",
            "}\n\n",
            "part asm {\n",
            "  large = wheel {}\n",
            "}\n",
        ),
    )?;
    write_file(
        &fail_contract,
        r#"{
  "version": 1,
  "deliverables": {
    "detail_sheets": [
      { "part": "missing_gear", "require_gdt": true },
      { "part": "large", "require_gdt": true, "require_ra": true }
    ]
  }
}"#,
    )?;
    let out_fail = run_arc(&[
        "verify",
        "--fast",
        "--json",
        fail_main.to_str().unwrap_or(""),
    ])?;
    let stdout_fail = String::from_utf8_lossy(&out_fail.stdout);
    if out_fail.status.success() {
        return Err(format!("expected deliverables failure:\n{stdout_fail}"));
    }
    let parsed_fail: VerifyJson = serde_json::from_str(&stdout_fail)
        .map_err(|err| format!("parse fail json: {err}\n{stdout_fail}"))?;
    for needle in [
        "deliverables.detail_sheets.missing_gear",
        "deliverables.detail_sheets.large.gdt",
        "deliverables.detail_sheets.large.ra",
    ] {
        let Some(row) = parsed_fail.problems.iter().find(|p| p.at == needle) else {
            return Err(format!("missing `{needle}` in {:?}", parsed_fail.problems));
        };
        if row.cause != "check" || row.file != "design/contract.json" {
            return Err(format!("unexpected metadata in {row:?}"));
        }
    }
    Ok(())
}

#[test]
fn contract_datum_matches_nested_paths_and_reports_locations() -> Result<(), String> {
    let dir = temp_dir("datum_nested_pass")?;
    let main = dir.join("design/main.arcl");
    write_file(
        &main,
        "arc 0.1.0\n\npart pad {\n  body = cylinder { d = 40 mm, length = 10 mm }\n  cad = { marks = [{ datum = \"A\", face = \"body.side\" }] }\n}\npart base_part { foot = pad {} }\npart box_asm {\n  base = base_part {}\n  cad = { marks = [{ datum = \"B\", face = \"base.foot.body.start\" }] }\n}\npart reducer_asm { box = box_asm {} }\npart drive { reducer = reducer_asm {} }\n",
    )?;
    write_file(
        &dir.join("design/contract.json"),
        r#"{"version":1,"datums":[{"name":"A","part":"box.base"},{"name":"A","part":"reducer.box.base"},{"name":"A","part":"drive.reducer.box.base"},{"name":"B","part":"box.base"},{"name":"B","part":"reducer.box.base"}]}"#,
    )?;
    let out = run_arc(&["verify", "--fast", "--json", main.to_str().unwrap_or("")])?;
    if !out.status.success() {
        return Err(format!(
            "expected nested datum pass:\nstdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ));
    }

    let cases = [
        (
            "datum_nested_fail",
            "arc 0.1.0\n\npart plate { body = cylinder { d = 40 mm, length = 10 mm } }\npart marked {\n  body = cylinder { d = 40 mm, length = 10 mm }\n  cad = { marks = [{ datum = \"A\", face = \"body.side\" }] }\n}\npart box_asm {\n  base = plate {}\n  base2 = marked {}\n}\npart housing_asm { base = marked {} }\npart reducer_asm { box = box_asm {} }\npart drive {\n  reducer = reducer_asm {}\n  housing = housing_asm {}\n}\n",
            vec!["A on drive.housing.base", "A on drive.reducer.box.base2"],
        ),
        (
            "datum_none_fail",
            "arc 0.1.0\n\npart drive { body = cylinder { d = 40 mm, length = 10 mm } }\n",
            vec!["(found: none on reducer.box.base)"],
        ),
    ];
    for (name, src, needles) in cases {
        let fdir = temp_dir(name)?;
        let fmain = fdir.join("design/main.arcl");
        write_file(&fmain, src)?;
        write_file(
            &fdir.join("design/contract.json"),
            r#"{"version":1,"datums":[{"name":"A","part":"reducer.box.base"}]}"#,
        )?;
        let fout = run_arc(&["verify", "--fast", "--json", fmain.to_str().unwrap_or("")])?;
        let stdout = String::from_utf8_lossy(&fout.stdout);
        if fout.status.success() {
            return Err(format!("{name}: expected fail:\n{stdout}"));
        }
        let parsed: VerifyJson = serde_json::from_str(&stdout)
            .map_err(|err| format!("{name}: parse json: {err}\n{stdout}"))?;
        let Some(row) = parsed
            .problems
            .iter()
            .find(|p| p.at == "datum.reducer.box.base.A")
        else {
            return Err(format!("{name}: missing problem in {:?}", parsed.problems));
        };
        if !row
            .message
            .contains("missing contract datum `A` on part `reducer.box.base`")
            || row.message.contains("(found: A)")
        {
            return Err(format!("{name}: unexpected message `{}`", row.message));
        }
        for needle in needles {
            if !row.message.contains(needle) {
                return Err(format!("{name}: expected `{needle}` in `{}`", row.message));
            }
        }
    }
    Ok(())
}
