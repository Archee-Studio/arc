use std::fs;
use std::process::Command;

use serde_json::{Value, json};

fn arc(args: &[&str]) -> (i32, String) {
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(args)
        .output()
        .unwrap();
    let text = String::from_utf8([done.stdout, done.stderr].concat()).unwrap();
    (done.status.code().unwrap(), text)
}

fn at_root(args: &[&str]) -> (i32, String) {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .current_dir(root)
        .args(args)
        .output()
        .unwrap();
    let text = String::from_utf8([done.stdout, done.stderr].concat()).unwrap();
    (done.status.code().unwrap(), text)
}

fn rows(args: &[&str]) -> (i32, Vec<Value>) {
    let (code, text) = arc(args);
    (
        code,
        serde_json::from_str(&text).unwrap_or_else(|wrong| panic!("{wrong}\n{text}")),
    )
}

#[test]
fn a_value_asked_for_as_json_is_that_value_alone() {
    for (file, path, value, unit) in [
        (
            "tests/parts/shaft.arcl",
            "shaft.wheel.length",
            json!(80.0),
            "mm",
        ),
        ("tests/parts/gearbox.arcl", "gearbox.ratio", json!(3.0), ""),
        (
            "tests/parts/bracket.arcl",
            "bracket.material",
            json!("S235"),
            "",
        ),
    ] {
        let (code, found) = rows(&["read", file, path, "--json"]);
        assert_eq!((code, found.len()), (0, 1), "{path}");
        assert_eq!(found[0]["path"], path);
        assert_eq!(
            (&found[0]["value"], &found[0]["unit"]),
            (&value, &json!(unit))
        );
    }
}

#[test]
fn a_part_asked_for_as_json_gives_its_own_values_and_deeper_is_asked_for() {
    for (file, part) in [
        ("tests/parts/gearbox.arcl", "gearbox"),
        ("tests/parts/bracket.arcl", "bracket"),
    ] {
        let (_, own) = rows(&["read", file, part, "--json"]);
        let (_, deep) = rows(&["read", file, part, "--json", "--deep"]);
        assert!(!own.is_empty() && own.len() * 2 < deep.len(), "{part}");
        let steps = |row: &Value| row["path"].as_str().unwrap().matches('.').count();
        assert!(own.iter().all(|row| steps(row) == 1), "{part}");
        for row in own.iter().chain(&deep) {
            assert!(row["name"].is_string() && row["text"].is_string(), "{row}");
        }
    }
}

#[test]
fn a_path_not_there_stays_in_the_json_and_names_the_nearest() {
    let asked = ["gearbox.ratios", "gearbox.tip_d", "gearbox.ratio"];
    let (code, found) = rows(
        &[
            &["read", "tests/parts/gearbox.arcl"],
            &asked[..],
            &["--json"],
        ]
        .concat(),
    );
    assert_eq!(code, 0);
    let paths: Vec<&str> = found
        .iter()
        .map(|row| row["path"].as_str().unwrap())
        .collect();
    assert_eq!(paths, asked);
    let fix = |at: usize| found[at]["fix"].as_str().unwrap();
    assert!(fix(0).contains("`gearbox.ratio`"), "{}", fix(0));
    assert!(fix(1).contains("wheel.tip_d`"), "{}", fix(1));
    assert_eq!(found[2]["value"], 3.0);
}

#[test]
fn a_library_part_is_shown_from_the_file_that_has_it() {
    let (code, text) = arc(&["read", "std/split", "load_cycle", "gear_split"]);
    assert_eq!(code, 0, "{text}");
    assert!(
        text.starts_with("`load_cycle` is in std/drive, not std/split\nload_cycle — "),
        "{text}"
    );
    assert!(text.contains("\ngear_split — "), "{text}");
    let (code, text) = arc(&["read", "std/split", "load_cycel"]);
    assert_eq!(code, 2);
    assert!(
        text.contains("did you mean `load_cycle` of std/drive?"),
        "{text}"
    );
    let source = arc(&["read", "std/split", "load_cycle", "--source"]).1;
    assert!(source.contains("\npart load_cycle {"), "{source}");
}

#[test]
fn library_files_and_parts_have_json_cards() {
    let (code, all) = rows(&["read", "std/split", "--json"]);
    assert_eq!(code, 0);
    assert!(all.iter().any(|card| card["part"] == "gear_split"));
    let (code, one) = rows(&["read", "std/split", "load_cycle", "--json"]);
    assert_eq!((code, one.len()), (0, 1));
    assert_eq!(one[0]["file"], "std/drive");
    assert_eq!(
        one[0]["in"][0],
        json!({ "name": "steps", "kind": "list", "default": null })
    );
}

#[test]
fn a_value_that_stands_for_a_part_is_read_through() {
    let path = crate::place::own(module_path!()).join("through.arcl");
    let text = "arc 0.1.0\n\nuse std/joint\n\npart t {\n  grip = key_stress { d = 40 mm, length = 60 mm, torque = 100 Nm }\n}\n";
    fs::write(&path, text).unwrap();
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .args(["read", path.to_str().unwrap(), "grip.key.width"])
        .output()
        .unwrap();
    let said = String::from_utf8(done.stdout).unwrap();
    assert!(said.contains("width = 12 mm"), "{said}");
}

#[test]
fn a_read_exits_0_when_any_path_answers_and_2_when_none_does() {
    let file = "tests/parts/gearbox.arcl";
    let (code, text) = arc(&["read", file, "gearbox.ratios", "gearbox.ratio"]);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("has no `ratios`") && text.contains("gearbox.ratio = 3"));
    let (code, text) = arc(&["read", file, "gearbox.ratios", "gearbox.tips"]);
    assert_eq!(code, 2, "{text}");
    let (code, found) = rows(&["read", file, "gearbox.ratios", "gearbox.tips", "--json"]);
    assert_eq!((code, found.len()), (2, 2));
}

#[test]
fn fields_and_names_slice_the_rows_in_one_call() {
    let file = "tests/parts/shaft.arcl";
    let (code, text) = arc(&["read", file, "shaft.wheel", "--fields", "path,value,unit"]);
    assert_eq!(code, 0, "{text}");
    assert!(
        text.lines()
            .any(|line| line == "shaft.wheel.length\t80.0\tmm"),
        "{text}"
    );
    let asked = [
        "read",
        file,
        "--name",
        "length",
        "--fields",
        "path,value",
        "--json",
    ];
    let (code, found) = rows(&asked);
    assert_eq!(code, 0);
    let keys = |row: &Value| row.as_object().unwrap().keys().cloned().collect::<Vec<_>>();
    assert!(
        found.iter().all(|row| keys(row) == ["path", "value"]),
        "{found:?}"
    );
    assert!(
        found.iter().any(|row| row["path"] == "shaft.wheel.length"),
        "{found:?}"
    );
    let (code, text) = arc(&["read", file, "--name", "length"]);
    assert_eq!(code, 0, "{text}");
    assert!(
        text.lines()
            .any(|line| line == "shaft.wheel.length = 80 mm"),
        "{text}"
    );
    let (code, text) = arc(&["read", file, "--name", "nothing_here"]);
    assert_eq!(code, 2, "{text}");
    assert!(text.contains("is called `nothing_here`"), "{text}");
    let (code, text) = arc(&["read", file, "shaft.wheel.length", "--fields", "colour"]);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("no row has `colour`"), "{text}");
    let (code, text) = arc(&["read", "std/split", "--fields", "part,about"]);
    assert_eq!(code, 0, "{text}");
    assert!(
        text.lines().any(|line| line.starts_with("gear_split\t")),
        "{text}"
    );
}

#[test]
fn a_step_inside_one_value_is_told_from_a_missing_one() {
    let (code, text) = arc(&["read", "tests/parts/bracket.arcl", "bracket.cad.sheets"]);
    assert_eq!(code, 2, "{text}");
    assert!(text.contains("`bracket.cad` has no `sheets`"), "{text}");
    assert!(text.contains("it holds views"), "{text}");
    let (_, text) = arc(&["read", "tests/parts/bracket.arcl", "bracket.cad.views"]);
    assert!(text.contains("read whole"), "{text}");
}

#[test]
fn a_part_inside_the_design_is_built_by_its_short_name() {
    let folder = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("short_name");
    fs::create_dir_all(&folder).unwrap();
    let file = folder.join("drive.arcl");
    fs::write(
        &file,
        "arc 0.1.0\npart disc {\n  in d: length\n  body = cylinder { d = d, length = 20 mm }\n}\npart drive {\n  wheel = disc { d = 90 mm }\n}\n",
    )
    .unwrap();
    let file = file.to_str().unwrap();
    let (code, text) = arc(&["verify", file, "--part", "wheel"]);
    assert_eq!(code, 0, "{text}");
    let (code, text) = arc(&["verify", file, "--part", "wheels"]);
    assert!(code != 0 && text.contains("wheels"), "{text}");
}

#[test]
fn a_match_finds_the_library_part_whose_table_holds_the_row() {
    for file in ["std/bearing.arcl", "std/parts/bearing.arcl"] {
        for like in ["6310|6311|6410", "6310\\|6311", "6310"] {
            let (code, text) = at_root(&["read", file, "--compact", "--match", like]);
            assert_eq!(code, 0, "{file} {like}: {text}");
            assert!(text.starts_with("bearing_size="), "{file} {like}: {text}");
            assert!(!text.contains("no row says"), "{file} {like}: {text}");
        }
    }
    let (_, text) = arc(&[
        "read",
        "std/bearing.arcl",
        "--compact",
        "--match",
        "no_such_row_9",
    ]);
    assert!(text.contains("no row says"), "{text}");
}

#[test]
fn a_grep_style_bar_in_a_match_is_an_or() {
    let (code, text) = arc(&[
        "read",
        "std/bearing.arcl",
        "--match",
        "angular_size\\|thrust_size",
    ]);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("angular_size"), "{text}");
    assert!(text.contains("thrust_size"), "{text}");
    assert!(!text.contains("no row says"), "{text}");
}
