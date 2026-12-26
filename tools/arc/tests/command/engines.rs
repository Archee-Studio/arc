use std::fs;
use std::path::Path;
use std::process::Command;

use arc::ENGINES;
use serde_json::Value;

fn hints() -> impl Iterator<Item = &'static str> {
    ENGINES.iter().map(|engine| engine.hint)
}

fn run(args: &[&str]) -> (i32, String) {
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(args)
        .output()
        .unwrap();
    let text = String::from_utf8([done.stdout, done.stderr].concat()).unwrap();
    (done.status.code().unwrap(), text)
}

fn json(file: &str) -> (i32, Value) {
    let (code, text) = run(&["verify", file, "--json"]);
    (code, serde_json::from_str(&text).expect(&text))
}

fn value(report: &Value, hint: &str, check: &str) -> f64 {
    let found = report[hint]["findings"].as_array().unwrap();
    found.iter().find(|row| row["check"] == check).unwrap()["value"]
        .as_f64()
        .unwrap()
}

fn changed(test: &str, example: &str, from: &str, to: &str) -> String {
    let name = format!("tests/parts/{example}.arcl");
    let text = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(name)).unwrap();
    assert!(text.contains(from), "{example} has no {from}");
    let folder = crate::place::own(module_path!()).join(format!("{test}_{example}"));
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join(format!("{example}.arcl"));
    fs::write(&path, text.replace(from, to)).unwrap();
    path.to_str().unwrap().to_owned()
}

#[test]
fn each_example_asks_one_engine() {
    for (file, asked) in [
        ("arm", "cae"),
        ("supply", "cfd"),
        ("collar", "dfm"),
        ("tapped", "cam"),
    ] {
        let (code, report) = json(&format!("tests/parts/{file}.arcl"));
        assert_eq!(code, 0, "{file}: {report}");
        for hint in hints() {
            let keyed = report.get(hint).expect("every engine has a key");
            assert_eq!(keyed.is_null(), hint != asked, "{file} {hint}");
        }
    }
}

#[test]
fn the_numbers_match_hand_calculation() {
    let (_, arm) = json("tests/parts/arm.arcl");
    let inertia = 20.0 * 50.0_f64.powi(3) / 12.0;
    let bend = 100.0 * 1000.0_f64.powi(3) / (3.0 * 210_000.0 * inertia);
    assert!((value(&arm, "cae", "deflection") - bend).abs() < 1e-6);
    let stress = 100.0 * 1000.0 * 25.0 / inertia;
    assert!((value(&arm, "cae", "strength_beam") - stress).abs() < 0.05);

    let (_, supply) = json("tests/parts/supply.arcl");
    let speed = 3.0 / (998.2 * std::f64::consts::PI * 0.025_f64.powi(2));
    assert!((value(&supply, "cfd", "velocity") - speed).abs() < 1e-9);

    let (_, collar) = json("tests/parts/collar.arcl");
    assert!((value(&collar, "dfm", "min_wall") - 4.0).abs() < 1e-9);

    let (_, tapped) = json("tests/parts/tapped.arcl");
    let cone = 4.25 / 60.0_f64.to_radians().tan();
    assert!((value(&tapped, "cam", "drill") - 24.0 - cone).abs() < 1e-6);
}

#[test]
fn a_broken_limit_fails_at_its_line() {
    for (example, from, to, hint, check) in [
        ("arm", "load = 100 N", "load = 2 kN", "cae", "strength_beam"),
        ("supply", "most = 3", "most = 1", "cfd", "velocity"),
        (
            "collar",
            "bore = 40 mm",
            "bore = 47.4 mm",
            "dfm",
            "min_wall",
        ),
    ] {
        let file = changed("limit", example, from, to);
        let (code, text) = run(&["verify", &file]);
        assert_eq!(code, 1, "{text}");
        let line = fs::read_to_string(&file)
            .unwrap()
            .lines()
            .position(|line| line.trim_start().starts_with(&format!("{hint} =")))
            .unwrap();
        let place = format!(":{} ", line + 1);
        assert!(
            text.lines()
                .any(|row| row.contains(&place) && row.contains(&format!("{hint} {check}"))),
            "{text}"
        );
    }
}

#[test]
fn a_record_that_does_not_read_says_so() {
    let file = changed("record", "arm", "nu = 0.3", "poisson = 0.3");
    let (code, text) = run(&["verify", &file]);
    assert_eq!(code, 1);
    assert!(text.contains("poisson"), "{text}");
    let file = changed("record", "tapped", "depth = bore.length", "depth = 60 mm");
    let (code, text) = run(&["verify", &file]);
    assert_eq!(code, 1, "{text}");
}

#[test]
fn a_curved_outline_is_not_guessed_at() {
    let file = changed(
        "curve",
        "collar",
        "length = 40 mm",
        "length = 40 mm, end_round = 1 mm",
    );
    let (code, text) = run(&["verify", &file]);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("has a curved outline"), "{text}");
    assert!(!text.contains("min_wall"), "{text}");
}

#[test]
fn engines_not_asked_are_named() {
    let (code, text) = run(&["verify", "tests/parts/bracket.arcl", "--full"]);
    assert_eq!(code, 0);
    for hint in hints() {
        assert!(text.contains(&format!("({hint})")), "{text}");
    }
}

#[test]
fn engine_hints_match_design_hints() {
    assert_eq!(arc::ENGINE_HINTS, arc_design::HINTS);
    for engine in ENGINES {
        assert!(arc::ENGINE_HINTS.contains(&engine.hint));
    }
}
