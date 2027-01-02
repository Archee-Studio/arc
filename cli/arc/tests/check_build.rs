use arc_cli::{EXIT_OK, run_cli};
use arc_sys::fs::{Fs, MemFs};

fn pin(members: &str) -> String {
    format!(
        "use std.mcad.shape.{{cylinder, revolve}}\nuse std.paper.{{Paper, View, Mark}}\n\npart Pin() {{\n    bar = cylinder(d: 40 mm, length: 60 mm)\n    cap = cylinder(d: 60 mm, length: 10 mm)\n    join cap on bar.end\n{members}\n}}\n"
    )
}

fn run(source: &str, words: &[&str]) -> (i32, String) {
    let mut fs = MemFs::new();
    let wrote = fs.write_atomic("pin.arcl", source.as_bytes());
    assert!(wrote.is_ok(), "{wrote:?}");
    let words: Vec<String> = words.iter().map(|word| (*word).to_owned()).collect();
    let out = run_cli(&words, &mut fs);
    (out.exit_code, out.stdout + &out.stderr)
}

fn refused(members: &str, place: &str, wanted: &str) {
    let source = pin(members);
    let (built, said) = run(&source, &["build", "pin.arcl", "--emit", "svg"]);
    assert_ne!(built, EXIT_OK, "{members}\n{said}");
    let (checked, said) = run(&source, &["check", "pin.arcl"]);
    assert_ne!(checked, EXIT_OK, "{members}");
    assert!(said.contains(&format!("pin.arcl:{place}: ")) && said.contains(wanted), "{members}\n{said}");
}

#[test]
fn a_part_that_builds_passes() {
    let source = pin("    bore = cut(cylinder(d: 20 mm @ H7, length: 10 mm))\n    join bore in cap.end\n    paper = Paper { size: \"A3\", views: [View { from: \"front\" }] }");
    assert_eq!(run(&source, &["build", "pin.arcl", "--emit", "svg"]).0, EXIT_OK);
    assert_eq!(run(&source, &["check", "pin.arcl"]).0, EXIT_OK);
}

#[test]
fn what_build_refuses_check_refuses_with_its_place() {
    refused("    a = 4 mm / (bar.d - 40 mm)", "8:9", "division by zero");
    refused("    a = 40 mm\n    b = a.min", "9:9", "`.min` needs a size with a tolerance or a fit");
    refused("    require bar.d > 50 mm, \"too thin\"", "8:5", "too thin");
    refused("    hole = cut(cylinder(d: 5 mm, length: 5 mm))\n    join hole in bar.edn", "9:22", "it has start, end, side");
    refused(
        "    hole = cut(cylinder(d: 5 mm, length: 5 mm))\n    join hole in bar.end {\n        at = 300 mm\n    }",
        "8:5",
        "`pin.hole` removes nothing",
    );
    refused("    peg = cylinder(d: 0 mm - 4 mm, length: 5 mm)\n    join peg on cap.end", "8:20", "a cylinder needs a size, with `d` = -4 mm");
    refused("    paper = Paper { views: [View { from: \"front\" }], marks: [Mark { of: \"baar\", sizes: [\"diameter\"] }] }", "8:74", "`baar`");
}

#[test]
fn a_part_that_needs_inputs_is_not_worked_out() {
    let source = "use std.mcad.shape.{cylinder}\npart Pin(d: Length) {\n    bar = cylinder(d: d, length: 60 mm)\n    require d > 50 mm, \"too thin\"\n}\n";
    let (code, said) = run(source, &["check", "pin.arcl"]);
    assert!(code == EXIT_OK && said.contains("rules not run: the part needs inputs"), "{said}");
}

const RULED: &str = r#"use std.mcad.shape.{cylinder}

type Thick = Length require self > 12 mm

fn half(d: Length) -> Length
    require d > 20 mm
    require result < 50 mm, "half of ${d / (1 mm)} mm is too much"
{ d / 2 }

fn third(d: Length) -> Thick { d / 3 }

pub part Peg(d: Length) require d > 20 mm {
    body = cylinder(d: d, length: 30 mm)
}

pub part Rod(d: Thick) {
    body = cylinder(d: d, length: 30 mm)
}

pub part Unit() {
    PLACE
}
"#;

#[test]
fn a_rule_in_a_header_is_checked_wherever_it_stands() {
    for (place, said) in [
        ("pin = Peg(d: 10 mm)", "`d > 20 mm` must hold, with `d` = 10 mm"),
        ("pin = Peg(d: half(60 mm)).body", ""),
        ("let long = Peg(d: 10 mm).d\n    pin = Peg(d: 30 mm)", "`d > 20 mm` must hold, with `d` = 10 mm"),
        ("let pins = [for d in [30 mm, 10 mm] { Peg(d: d) }]\n    pin = Peg(d: 30 mm)", "`d > 20 mm` must hold, with `d` = 10 mm"),
        ("pin = Peg(d: half(18 mm))", "`d > 20 mm` must hold, with `d` = 18 mm"),
        ("pin = Peg(d: half(120 mm))", "half of 120 mm is too much"),
        ("pin = Peg(d: third(66 mm))", ""),
        ("pin = Peg(d: third(33 mm))", "the result of `third` is 11 mm, and `Thick` asks for `self > 12 mm`"),
        ("rod = Rod(d: 10 mm)", "`d` is 10 mm, and `Thick` asks for `self > 12 mm`"),
        ("let wide: Thick = 10 mm\n    pin = Peg(d: 30 mm)", "`wide` is 10 mm, and `Thick` asks for `self > 12 mm`"),
    ] {
        let source = RULED.replace("PLACE", place);
        let want = i32::from(!said.is_empty());
        for words in [&["check", "pin.arcl"][..], &["build", "pin.arcl", "--emit", "bom", "-o", "out"], &["test", "pin.arcl"]] {
            let (code, told) = run(&source, words);
            assert!(code == want && told.contains(said), "{words:?} {place}: {code} {told}");
        }
    }
}

#[test]
fn a_broken_rule_says_where_its_part_is_used() {
    let (_, told) = run(&RULED.replace("PLACE", "pin = Peg(d: 10 mm)"), &["check", "pin.arcl"]);
    assert!(told.contains("(`unit.pin`, used at line 21)") && told.contains("summary: 1 errors"), "{told}");
}

#[test]
fn a_rule_without_a_shape_is_checked() {
    let source = "pub part Unit(p: Pressure = 10 MPa) {\n    require p > 20 MPa, \"too low\"\n}\n";
    let (code, told) = run(source, &["check", "pin.arcl"]);
    assert!(code == 1 && told.contains("too low"), "{told}");
}

#[test]
fn a_test_fails_when_a_part_in_it_breaks_a_rule() {
    let source = "pub part Seat(p: Pressure) require p > 20 MPa, \"too low\" {\n    q = 2 * p\n}\n\ntest \"seat\" {\n    let seat = Seat(p: 10 MPa)\n    require seat.q == 20 MPa\n}\n";
    let (code, told) = run(source, &["test", "pin.arcl"]);
    assert!(code == 1 && told.contains("too low"), "{told}");
}

#[test]
fn misspelled_paper_and_cad_settings_are_refused() {
    let cad = |fields: &str| {
        format!(
            "use std.mcad.shape.{{cylinder}}\nuse std.paper.sheet.{{Cad}}\npub part Pin() {{\n    body = cylinder(d: 20 mm, length: 40 mm)\n    cad = Cad {{ {fields} }}\n}}\n"
        )
    };
    for (fields, want) in [
        ("projection: \"frist\"", "did you mean `first`"),
        ("half: \"upeer\"", "did you mean `upper`"),
        ("units: \"metrc\"", "did you mean `metric`"),
        ("numbers: \"circel\"", "did you mean `circle`"),
        ("views: [\"frnt\"]", "did you mean `front`"),
    ] {
        let (code, told) = run(&cad(fields), &["check", "pin.arcl"]);
        assert!(code != EXIT_OK && told.contains(want), "{fields}: {code} {told}");
    }
    let dyn_paper = |key: &str, val: &str| {
        format!(
            "use std.mcad.shape.{{cylinder}}\nuse std.paper.{{Paper}}\npub part Pin() {{\n    let bad = \"{val}\"\n    body = cylinder(d: 20 mm, length: 40 mm)\n    paper = Paper {{ {key}: bad }}\n}}\n"
        )
    };
    for (key, val, want) in [
        ("size", "A99", "no sheet size `A99`"),
        ("standard", "ISOO", "no standard `ISOO`"),
        ("language", "zz", "language is \"en\" or \"vi\""),
    ] {
        let (code, told) = run(&dyn_paper(key, val), &["build", "pin.arcl", "--emit", "svg"]);
        assert!(code != EXIT_OK && told.contains(want), "{key}={val}: {code} {told}");
    }
}

#[test]
fn test_require_reads_fea_answers_and_reports_not_run_without_flag() {
    let src = "use std.mcad.shape.{block}\nuse std.sim.{Sim, Load}\npub part Arm() {\n    material = \"C45\"\n    body = block(length: 60 mm, width: 20 mm, height: 20 mm)\n    sim = Sim { supports: [\"body.start\"], loads: [Load { on: \"body.end\", force: [0 N, 0 N, -1 kN] }] }\n}\ntest \"holds\" {\n    let arm = Arm()\n    require arm.fea.reserve >= 1.0 && arm.fea.stress < 400 MPa && arm.fea.moved > 0 mm && arm.fea.limit > 100 MPa\n}\n";
    let (code, told) = run(src, &["check", "pin.arcl"]);
    assert_eq!(code, EXIT_OK, "{told}");
    let (_, skipped) = run(src, &["test", "pin.arcl"]);
    assert!(skipped.contains("[not run] holds") && skipped.contains("pass --fea"), "{skipped}");
    let (code, passed) = run(src, &["test", "pin.arcl", "--fea"]);
    assert_eq!(code, EXIT_OK, "{passed}");
    assert!(passed.contains("[ok] holds") && passed.contains("[ok] strength"), "{passed}");
    let (code, failed) = run(&src.replace("1.0", "100.0"), &["test", "pin.arcl", "--fea"]);
    assert_ne!(code, EXIT_OK);
    assert!(failed.contains("[FAIL] holds"), "{failed}");
    let (code, bad) = run(&src.replace("arm.fea.stress", "arm.fea.stres"), &["check", "pin.arcl"]);
    assert_ne!(code, EXIT_OK);
    assert!(bad.contains("did you mean `stress`"), "{bad}");
}

#[test]
fn part_body_require_reads_fea_under_check_and_test_fea() {
    let src = "use std.mcad.shape.{block}\nuse std.sim.{Sim, Load}\npub part Arm() {\n    material = \"C45\"\n    body = block(length: 60 mm, width: 20 mm, height: 20 mm)\n    sim = Sim { supports: [\"body.start\"], loads: [Load { on: \"body.end\", force: [0 N, 0 N, -1 kN] }] }\n    require fea.reserve >= 1.5, \"reserve too low\"\n}\n";
    let (code, no_flag) = run(src, &["check", "pin.arcl"]);
    assert_eq!(code, EXIT_OK, "{no_flag}");
    assert!(no_flag.contains("[not run]") && no_flag.contains("pass --fea"), "{no_flag}");
    let (code, passed) = run(src, &["check", "pin.arcl", "--fea"]);
    assert_eq!(code, EXIT_OK, "{passed}");
    assert!(!passed.contains("[not run]"), "{passed}");
    let (code, failed) = run(&src.replace("1.5", "100.0"), &["check", "pin.arcl", "--fea"]);
    assert_ne!(code, EXIT_OK, "{failed}");
    assert!(failed.contains("reserve too low"), "{failed}");
    let (code, json_no_flag) = run(src, &["check", "--json", "pin.arcl"]);
    assert_eq!(code, EXIT_OK, "{json_no_flag}");
    assert!(json_no_flag.contains("\"status\":\"not run\""), "{json_no_flag}");
    let (code, typo) = run(&src.replace("fea.reserve", "fea.resrve"), &["check", "pin.arcl"]);
    assert_ne!(code, EXIT_OK, "{typo}");
    assert!(typo.contains("did you mean `reserve`"), "{typo}");
    let with_test = format!("{src}test \"arm_builds\" {{\n    let arm = Arm()\n    require arm.body.length == 60 mm\n}}\n");
    let (code, t_no_flag) = run(&with_test, &["test", "pin.arcl"]);
    assert_eq!(code, EXIT_OK, "{t_no_flag}");
    let (code, t_pass) = run(&with_test, &["test", "pin.arcl", "--fea"]);
    assert_eq!(code, EXIT_OK, "{t_pass}");
    let (code, t_fail) = run(&with_test.replace("1.5", "100.0"), &["test", "pin.arcl", "--fea"]);
    assert_ne!(code, EXIT_OK, "{t_fail}");
    assert!(t_fail.contains("reserve too low"), "{t_fail}");
}
