use std::fs;
use std::path::Path;
use std::process::Command;

use serde_json::Value;

fn verify(name: &str, body: &str, rest: &[&str]) -> (i32, String) {
    let path = crate::place::own(module_path!()).join(format!("{name}.arcl"));
    fs::write(&path, format!("arc 0.1.0\n\n{body}")).unwrap();
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .arg("verify")
        .arg(&path)
        .args(rest)
        .output()
        .unwrap();
    let text = [done.stdout, done.stderr].concat();
    (
        done.status.code().unwrap(),
        String::from_utf8(text).unwrap(),
    )
}

fn failure(name: &str, body: &str) -> Value {
    let (code, text) = verify(name, body, &["--json"]);
    assert_eq!(code, 1, "{text}");
    let report: Value = serde_json::from_str(&text).unwrap();
    report["failures"][0].clone()
}

fn ring(d: &str, wall: &str, outer: &str, most: &str) -> String {
    format!(
        "part ring {{\n  in d = 20 mm{d}\n  in wall = 8 mm{wall}\n  in outer = 30 mm{outer}\n  bore = d\n  check outer <= {most}\n  check (outer - bore) / 2 >= wall, \"too thin\"\n  check bore >= 16 mm\n}}\n"
    )
}

const FACT: &str = " given \"the brief\"";

#[test]
fn an_assumption_moves_and_a_given_value_stays() {
    let body = ring(FACT, " assumed \"a guess\"", FACT, "30 mm");
    let (code, text) = verify("ring_free", &body, &[]);
    assert_eq!(code, 1, "{text}");
    for line in [
        "off by 3 mm; rests on d = 20 mm, given \"the brief\"; wall = 8 mm, assumed \"a guess\"",
        "way out: wall = 5 mm (now 8 mm, assumed); every other check holds there",
        "leave as they are: outer = 36 mm (now 30 mm, given) breaks `outer <= 30 mm`",
    ] {
        assert!(text.contains(line), "{line}\n{text}");
    }
    let found = failure("ring_json", &body);
    assert_eq!(found["answer"], "way_out");
    assert_eq!(found["gap"]["value"], 3.0);
    assert_eq!(found["inputs"][1]["basis"], "assumed");
    assert_eq!(found["ways"][0]["moves"][0]["to"]["value"], 5.0);
}

#[test]
fn limits_that_cannot_meet_are_named_and_the_fact_to_change_is_set_apart() {
    let found = failure("ring_shut", &ring("", FACT, "", "30 mm"));
    assert_eq!(found["answer"], "conflict");
    assert_eq!(found["conflict"]["proven"], true);
    assert_eq!(found["conflict"]["checks"].as_array().unwrap().len(), 3);
    let ask = &found["conflict"]["smallest_changes"][0]["moves"][0];
    assert_eq!(
        (&ask["path"], &ask["basis"]),
        (&"ring.wall".into(), &"given".into())
    );
}

#[test]
fn two_inputs_move_when_one_is_not_enough() {
    let found = failure("ring_two", &ring("", FACT, "", "33 mm"));
    assert_eq!(found["answer"], "way_out");
    let moves = found["ways"][0]["moves"].as_array().unwrap();
    let size = |at: usize| moves[at]["to"]["value"].as_f64().unwrap();
    assert!((size(0) - size(1)).abs() >= 16.0, "{moves:?}");
}

#[test]
fn a_curve_is_searched_and_never_called_impossible() {
    let body = format!(
        "part bar {{\n  in load = 20 kN{FACT}\n  in d = 12 mm\n  rod = cylinder {{ d = d, length = 90 mm }}\n  check load / (pi / 4 * rod.d ^ 2) <= 120 MPa\n  check rod.d ^ 2 <= 150 mm^2\n}}\n"
    );
    let (_, text) = verify("bar", &body, &[]);
    assert!(
        text.contains("no way out found from 1/10 to 10 times"),
        "{text}"
    );
    assert!(!text.contains("cannot hold"), "{text}");
    let found = failure("bar_json", &body);
    assert_eq!(found["conflict"]["proven"], false);
}

#[test]
fn a_way_out_that_makes_parts_clash_is_not_one() {
    let body = "part cube {\n  in size: length\n  body = block { length = size, width = size, height = size }\n}\n\npart pair {\n  in size = 10 mm\n  a = cube { size = size }\n  b = cube { size = 10 mm }\n  join b on a { across = 12 mm }\n  check size >= 18 mm\n}\n";
    let found = failure("pair_clash", body);
    assert_ne!(found["answer"], "way_out", "{found}");
    let broken = found["ways"][0]["breaks"][0].as_str().unwrap();
    assert!(broken.contains("share space"), "{broken}");
}

#[test]
fn a_rule_shows_its_way_out_too() {
    let rule = crate::place::own(module_path!()).join("thick.arql");
    fs::write(
        &rule,
        "arc 0.1.0\n\nrule thick {\n  for t in tube\n  check (t.d - t.bore) / 2 >= 4 mm\n}\n",
    )
    .unwrap();
    let body = "part pipe {\n  in bore = 24 mm\n  body = tube { d = 30 mm, bore = bore, length = 50 mm }\n}\n";
    let (code, text) = verify("pipe", body, &[rule.to_str().unwrap()]);
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("way out: bore = 22 mm (now 24 mm)"), "{text}");
}

const LINE: &str = "part line {\n  in gear = 60 mm\n  in near = 25 mm\n  in far = 28 mm\n  before = cylinder { d = 40 mm, length = near }\n  wheel = cylinder { d = 120 mm, length = gear }\n  after = cylinder { d = 40 mm, length = far }\n  join before, wheel, after\n}\n";
const MIDWAY: &str = "arc 0.1.0\n\nrule midway {\n  for l in line\n  check l.before.length == l.after.length\n  say \"the gear sits midway\"\n}\n";

fn folder(name: &str, rest: &[&str]) -> (i32, String) {
    let folder = crate::place::own(module_path!()).join(name);
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("line.arcl"), format!("arc 0.1.0\n\n{LINE}")).unwrap();
    fs::write(folder.join("rules.arql"), MIDWAY).unwrap();
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .arg("verify")
        .arg(&folder)
        .args(rest)
        .output()
        .unwrap();
    let text = String::from_utf8([done.stdout, done.stderr].concat()).unwrap();
    (done.status.code().unwrap(), text)
}

#[test]
fn a_folder_runs_the_rules_that_lie_in_it() {
    let (code, text) = folder("ruled", &[]);
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("the gear sits midway"), "{text}");
    assert!(text.contains("0 of 1 rule test"), "{text}");
    let (code, text) = folder("ruled_json", &["--json"]);
    assert_eq!(code, 1, "{text}");
    let report: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(report["rules"]["line.arcl"][0]["pass"], false);
    assert_eq!(report["problems"][0]["cause"], "rule");
}

#[test]
fn one_file_names_the_rules_beside_it_and_equal_sizes_have_a_way_out() {
    folder("beside", &[]);
    let folder = crate::place::own(module_path!()).join("beside");
    let run = |rest: &[&Path]| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_arc"));
        command.arg("verify").args(rest);
        String::from_utf8(command.output().unwrap().stdout).unwrap()
    };
    let text = run(&[&folder.join("line.arcl")]);
    assert!(text.contains("rules.arql: not run on one file"), "{text}");
    let text = run(&[&folder.join("line.arcl"), &folder.join("rules.arql")]);
    assert!(text.contains("way out: far = 25 mm (now 28 mm)"), "{text}");
}
