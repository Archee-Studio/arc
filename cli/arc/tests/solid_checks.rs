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
fn the_parts_list_and_the_digest_come_from_the_solved_machine() {
    let mut fs = shop();
    let holder = |bore: u32| {
        format!("use shapes.{{Holder}}\n\npub part Cell() {{\n    left = Holder(bore: {bore} mm)\n    right = Holder(bore: {bore} mm)\n    join right on left\n}}\n")
    };
    let shapes = "use std.mcad.shape.{block}\n\npub part Holder(bore: Length = 20 mm) {\n    name = \"Holder\"\n    material = \"C45\"\n    base = block(60 mm, bore, 20 mm)\n}\n";
    assert!(fs.write_atomic("shapes.arcl", shapes.as_bytes()).is_ok());
    let mut said = Vec::new();
    for (at, bore) in [("a", 20), ("b", 24), ("c", 20)] {
        assert!(fs.write_atomic("cell.arcl", holder(bore).as_bytes()).is_ok());
        let out = run_cli(&args(&["build", "cell.arcl", "--emit", "ir,bom,wat,dossier", "-o", at]), &mut fs);
        assert_eq!(out.exit_code, EXIT_OK, "stderr: {}", out.stderr);
        let digest = out.stdout.lines().find_map(|line| line.split("world_digest=").nth(1));
        said.push(digest.unwrap_or_default().to_owned());
    }
    let read = |path: &str| String::from_utf8_lossy(&fs.read(path).unwrap_or_default()).into_owned();
    let csv = read("a/bom/bom.csv");
    assert!(csv.contains("1,Holder,2,C45,"), "{csv}");
    assert!(read("a/bom/bom.json").contains("\"total_instances\": 2"));
    for file in ["ir/design.air", "wasm/design.wat", "doc/dossier.md", "bom/bom.json"] {
        assert_ne!(read(&format!("a/{file}")), read(&format!("b/{file}")), "{file}");
        assert_eq!(read(&format!("a/{file}")), read(&format!("c/{file}")), "{file}");
    }
    assert_eq!(said.first(), said.get(2));
    assert_ne!(said.first(), said.get(1));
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
fn a_part_with_a_load_and_a_support_is_answered_or_says_what_is_missing() {
    let arm = r#"use std.mcad.shape.{block}
use std.sim.{Sim, Load}

pub part Arm() {
    material = "C45"
    body = block(length: 60 mm, width: 20 mm, height: 20 mm)
    sim = Sim { supports: ["body.start"], loads: [Load { on: "body.end", force: [0 N, 0 N, -1 kN] }] }
}
"#;
    let run = |old: &str, new: &str| {
        let mut fs = MemFs::new();
        assert!(fs.write_atomic("arm.arcl", arm.replace(old, new).as_bytes()).is_ok());
        run_cli(&args(&["test", "arm.arcl", "--fea"]), &mut fs)
    };
    let good = run("", "");
    assert_eq!(good.exit_code, EXIT_OK, "{}{}", good.stdout, good.stderr);
    for word in ["[ok] strength", "greatest stress", "greatest movement", "reserve", "on arm.body"] {
        assert!(good.stdout.contains(word), "{}", good.stdout);
    }
    let over = run("-1 kN", "-20 kN");
    assert_eq!(over.exit_code, EXIT_FAIL, "{}", over.stdout);
    assert!(over.stdout.contains("over the limit"), "{}", over.stdout);
    for (old, new, why) in [
        ("\"C45\"", "\"S690\"", "the limit of `S690` is unknown"),
        ("\"C45\"", "\"steel\"", "the limit of `steel` is unknown"),
        ("[\"body.start\"]", "[]", "no support"),
        ("body.end", "body.edge", "`body.edge` is not a face"),
    ] {
        let out = run(old, new);
        assert!(out.stdout.contains("[not run] strength") && out.stdout.contains(why), "{}", out.stdout);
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
