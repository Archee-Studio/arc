use std::collections::BTreeSet;

use arc_cad::mcad::{SOLID_FORMATS, validate_glb};
use arc_cli::{EXIT_FAIL, EXIT_OK, run_cli};
use arc_sys::fs::{Fs, MemFs};

const BRACKET: &str = r#"use std.mcad.shape.{block}

pub part Bracket() {
    material = "Al6061-T6"
    base = block(120 mm, 40 mm, 20 mm)
}
"#;

const SPINDLE: &str = r#"use std.mcad.shape.{cylinder}

pub part Spindle() {
    material = "C45"
    body = cylinder(30 mm, 90 mm)
}
"#;

const NO_SOLID: &str = r#"pub part ReliefValve(p: Pressure = 10 MPa per given("spec")) {
    require p > 0 MPa, "positive"
}
"#;

fn args(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

fn shop() -> MemFs {
    let mut fs = MemFs::new();
    for (name, source) in [
        ("bracket.arcl", BRACKET),
        ("spindle.arcl", SPINDLE),
        ("valve.arcl", NO_SOLID),
    ] {
        assert!(fs.write_atomic(name, source.as_bytes()).is_ok());
    }
    fs
}

#[test]
fn two_designs_give_two_files_in_every_solid_format() {
    let mut fs = shop();
    let list = SOLID_FORMATS.join(",");
    for name in ["bracket", "spindle"] {
        let file = format!("{name}.arcl");
        let out = run_cli(&args(&["build", &file, "--emit", &list, "-o", "out"]), &mut fs);
        assert_eq!(out.exit_code, EXIT_OK, "stderr: {}", out.stderr);
    }
    for format in SOLID_FORMATS {
        let read = |name: &str| fs.read(&format!("out/{name}.{format}")).unwrap_or_default();
        let (bracket, spindle) = (read("bracket"), read("spindle"));
        assert!(!bracket.is_empty() && !spindle.is_empty(), "{format} is empty");
        let shape = |bytes: &[u8]| {
            let text = String::from_utf8_lossy(bytes).replace("spindle", "bracket");
            text.lines().map(str::to_owned).collect::<BTreeSet<_>>()
        };
        assert_ne!(shape(&bracket), shape(&spindle), "{format} does not follow the design");
        let into = format!("one.{format}");
        let out = run_cli(&args(&["build", "bracket.arcl", "--into", &into]), &mut fs);
        assert_eq!(out.exit_code, EXIT_OK, "stderr: {}", out.stderr);
        assert_eq!(fs.read(&into).unwrap_or_default(), bracket, "{format}");
    }
    let glb = fs.read("out/bracket.glb").unwrap_or_default();
    assert!(validate_glb(&glb).is_ok());
    let text = String::from_utf8_lossy(&glb);
    assert!(text.contains("Al6061-T6"), "the material is the stated one");
}

#[test]
fn a_design_with_no_solid_says_so_and_writes_nothing() {
    let mut fs = shop();
    for format in SOLID_FORMATS {
        let list = format!("bom,{format}");
        let into = format!("valve.{format}");
        for call in [
            args(&["build", "valve.arcl", "--emit", &list, "-o", "out"]),
            args(&["build", "valve.arcl", "--into", &into]),
        ] {
            let out = run_cli(&call, &mut fs);
            assert_eq!(out.exit_code, EXIT_FAIL, "stdout: {}", out.stdout);
            assert!(out.stderr.contains("has no solid"), "{}", out.stderr);
        }
        assert!(!fs.exists(&into).unwrap_or(true));
        assert!(!fs.exists(&format!("out/valve.{format}")).unwrap_or(true));
    }
    assert!(!fs.exists("out/bom.csv").unwrap_or(true));
}

#[test]
fn formats_without_a_writer_are_refused() {
    let mut fs = shop();
    for format in ["iges", "3mf"] {
        let into = format!("bracket.{format}");
        for call in [
            args(&["build", "bracket.arcl", "--emit", format, "-o", "out"]),
            args(&["build", "bracket.arcl", "--into", &into]),
        ] {
            let out = run_cli(&call, &mut fs);
            assert_ne!(out.exit_code, EXIT_OK, "stdout: {}", out.stdout);
            assert!(out.stderr.contains("unsupported"), "{}", out.stderr);
        }
    }
}

#[test]
fn clash_reads_the_solids_of_the_machine() {
    let mut fs = shop();
    let out = run_cli(&args(&["test", "bracket.arcl"]), &mut fs);
    assert_eq!(out.exit_code, EXIT_OK, "stderr: {}", out.stderr);
    assert!(out.stdout.contains("1 solid body(s)"), "{}", out.stdout);
    assert!(out.stdout.contains("clash: 0 interference(s)"), "{}", out.stdout);
    assert!(out.stdout.contains("motion: not run"), "{}", out.stdout);
}

#[test]
fn verify_fea_says_not_run_and_why() {
    let mut fs = shop();
    for (name, why) in [
        ("bracket.arcl", "states no load and no support"),
        ("valve.arcl", "no solid bodies"),
    ] {
        let human = run_cli(&args(&["test", name, "--fea"]), &mut fs);
        let json = run_cli(&args(&["test", name, "--fea", "--json"]), &mut fs);
        assert!(human.stdout.contains("fea: not run"), "{}", human.stdout);
        assert!(json.stdout.contains("\"status\":\"not run\""), "{}", json.stdout);
        for said in [&human.stdout, &json.stdout] {
            assert!(said.contains(why), "{said}");
            for word in ["safety_factor", "passed_yield", "von_mises"] {
                assert!(!said.contains(word), "{said}");
            }
        }
    }
}

#[test]
fn verify_reports_not_run_for_model_without_solids() {
    let mut fs = shop();
    let human = run_cli(&args(&["test", "valve.arcl"]), &mut fs);
    assert_eq!(human.exit_code, EXIT_OK, "stderr: {}", human.stderr);
    for check in ["clash", "motion", "assembly_order", "fea"] {
        assert!(human.stdout.contains(&format!("{check}: not run")), "{}", human.stdout);
    }
}
