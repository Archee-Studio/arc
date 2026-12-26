use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use arc::{Record, Value};
use arc_design::{Library, PartMemo, design, design_with_memo};

fn run(folder: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_arc"))
        .current_dir(folder)
        .args(args)
        .output()
        .unwrap()
}

fn output(done: &Output) -> String {
    String::from_utf8([done.stdout.clone(), done.stderr.clone()].concat()).unwrap()
}

const SOURCE: &str = "arc 0.1.0\n\npart tank {\n  in d = 30 mm\n  body = cylinder { d = d, length = 50 mm }\n  cad = { views = [\"front\"], oil = false }\n  check d > 0 mm\n}\n";

#[test]
fn preview_conflict_and_upgrade_are_project_wide() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let file = dir.join("tank.arcl");
    fs::write(&file, SOURCE).unwrap();
    let denied = run(dir, &["verify", "tank.arcl", "--deny-deprecated", "--json"]);
    assert_eq!(denied.status.code(), Some(1), "{}", output(&denied));
    assert!(output(&denied).contains("ARC1002"));
    let preview = run(dir, &["migrate", ".", "--dry-run"]);
    assert!(
        preview.status.success() && output(&preview).contains("would migrate"),
        "{}",
        output(&preview)
    );
    assert_eq!(fs::read_to_string(&file).unwrap(), SOURCE);
    let second = dir.join("z.arcl");
    fs::write(
        &second,
        SOURCE.replace("oil = false", "oil = false, medium = false"),
    )
    .unwrap();
    let conflict = run(dir, &["migrate", "."]);
    assert!(
        !conflict.status.success() && output(&conflict).contains("ARC1003"),
        "{}",
        output(&conflict)
    );
    assert_eq!(fs::read_to_string(&file).unwrap(), SOURCE);
    fs::write(&second, SOURCE).unwrap();
    let migrated = run(dir, &["migrate", "."]);
    assert!(migrated.status.success(), "{}", output(&migrated));
    for path in [&file, &second] {
        assert!(fs::read_to_string(path).unwrap().contains("medium = false"));
    }
    let again = run(dir, &["migrate", "."]);
    assert!(again.status.success() && again.stdout.is_empty());
    assert!(
        run(dir, &["verify", "tank.arcl", "--deny-deprecated"])
            .status
            .success()
    );
}

#[test]
fn strict_refuses_incomplete_single_and_folder_even_when_filtered() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/compat/v0_1");
    for file in ["collar.arcl", "."] {
        assert!(run(&dir, &["verify", file]).status.success());
        for flags in [vec!["--full"], vec!["--json", "--only", "fail"]] {
            let mut args = vec!["verify", file, "--strict"];
            args.extend(flags);
            let done = run(&dir, &args);
            assert_eq!(done.status.code(), Some(1), "{}", output(&done));
            assert!(output(&done).contains("ARC1001"), "{}", output(&done));
        }
    }
    assert_eq!(
        run(&dir, &["verify", "collar.arcl", "--strict", "--fast"])
            .status
            .code(),
        Some(2)
    );
}

#[test]
fn edits_preserve_cold_geometry_units_and_rule_results() {
    let mut memo = PartMemo::new();
    for version in ["0.1.0", "0.1.5", "0.2.0"] {
        for width in [1, 2, 9, 4, 1] {
            let text = format!(
                "arc {version}\npart tank {{\n  in x = {width} cm\n  in d = x * 2 + 1 mm\n  body = cylinder {{ d = d, length = 50 mm }}\n  check d > 30 mm\n}}\n"
            );
            let library = Library::load("tank.arcl", &|_| Some(text.clone())).unwrap();
            let cold = design(&library, None).unwrap();
            let warm = design_with_memo(&library, None, &mut memo).unwrap();
            assert_eq!(cold.1, warm.1);
            let d = warm.0.root.fact("d").and_then(Value::number).unwrap();
            assert_eq!(d.dims, [6, 0, 0, 0, 0]);
            assert_eq!(d.base, f64::from(width * 20 + 1));
            assert_eq!(warm.0.checks[0].pass, width >= 2);
            let record = Record {
                files: [("tank.arcl".into(), text)].into(),
                rules: [(
                    "size.arql".into(),
                    format!(
                        "arc {version}\nrule size {{\n  for t in tank\n  check t.d > 30 mm\n}}\n"
                    ),
                )]
                .into(),
            };
            let checked = record.check();
            assert_eq!(checked.rules["tank.arcl"][0].pass, width >= 2);
        }
    }
}

#[test]
fn release_snapshot_roundtrips_and_detects_removal() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let snapshot = run(dir, &["language", "--json"]);
    assert!(snapshot.status.success(), "{}", output(&snapshot));
    let text = output(&snapshot);
    for name in [
        "unit.mm",
        "cad.oil",
        "builtin.abs",
        "operator.+",
        "part.",
        "rule.",
        "syntax.",
    ] {
        assert!(text.contains(name), "{name}");
    }
    let path = dir.join("release.json");
    fs::write(&path, &text).unwrap();
    assert!(
        run(dir, &["language", "--against", "release.json"])
            .status
            .success()
    );
    fs::write(&path, text.replace("unit.mm\"", "unit.lost\"")).unwrap();
    let bad = run(dir, &["language", "--against", "release.json"]);
    assert!(!bad.status.success() && output(&bad).contains("ARC1006"));
}

#[test]
fn edition_is_explicit_and_downgrades_are_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let path = dir.join("tank.arcl");
    fs::write(&path, SOURCE).unwrap();
    let dry = run(
        dir,
        &[
            "migrate",
            "tank.arcl",
            "--edition",
            "0.2.0",
            "--dry-run",
            "--json",
        ],
    );
    assert!(dry.status.success(), "{}", output(&dry));
    let replacements: std::collections::BTreeMap<String, String> =
        serde_json::from_slice(&dry.stdout).unwrap();
    let next = &replacements["tank.arcl"];
    assert!(next.starts_with("arc 0.2.0") && next.contains("medium = false"));
    assert_eq!(fs::read_to_string(&path).unwrap(), SOURCE);
    assert!(
        run(dir, &["migrate", "tank.arcl", "--edition", "0.2.0"])
            .status
            .success()
    );
    let denied = run(dir, &["migrate", "tank.arcl", "--edition", "0.1.0"]);
    assert!(!denied.status.success() && output(&denied).contains("ARC1007"));
    assert_eq!(&fs::read_to_string(&path).unwrap(), next);
}

#[test]
fn edition_upgrade_keeps_comments_and_only_changes_the_version_bytes() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let path = dir.join("tank.arcl");
    let text = SOURCE
        .replace("oil = false", "medium = false")
        .replace("arc 0.1.0", "// 0.1.0 🔩\narc 0.1.0 // pinned 0.1.0")
        .replace('\n', "\r\n");
    fs::write(&path, &text).unwrap();
    let args = ["migrate", "tank.arcl", "--edition", "0.2.0"];
    let expected = text.replace("arc 0.1.0", "arc 0.2.0");
    for _ in 0..2 {
        let result = run(dir, &args);
        assert!(result.status.success(), "{}", output(&result));
        assert_eq!(fs::read_to_string(&path).unwrap(), expected);
    }
}

#[test]
fn combined_upgrade_keeps_header_and_list_notes_in_order() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let path = dir.join("tank.arcl");
    let text = SOURCE
        .replace("arc 0.1.0", "// drawing note\narc 0.1.0 // pin version")
        .replace(
            "oil = false",
            concat!(
                "oil = [\n",
                "    // fill note\n",
                "    { of = \"body\", high = -10 mm, low = -30 mm }\n",
                "    // drain note\n",
                "  ]",
            ),
        );
    fs::write(&path, &text).unwrap();
    let args = ["migrate", "tank.arcl", "--edition", "0.2.0"];
    let result = run(dir, &args);
    assert!(result.status.success(), "{}", output(&result));
    let next = fs::read_to_string(&path).unwrap();
    assert!(next.contains("arc 0.2.0 // pin version") && next.contains("medium = ["));
    let notes = |s: &str| {
        s.lines()
            .filter_map(|line| line.split_once("//").map(|(_, note)| note.to_owned()))
            .collect::<Vec<_>>()
    };
    assert_eq!(notes(&next), notes(&text));
}

#[test]
fn rigid_assembly_preserves_joint_contact_and_distances() {
    use arc_solid::{Pose, V3};
    let left = V3::new(0., 3., 4.);
    let right = V3::new(0., -1., 2.);
    for (cos, sin) in [(1., 0.), (0., 1.), (-1., 0.), (0., -1.), (0.6, 0.8)] {
        let pose = Pose::new(V3::new(2., -3., 7.), V3::X, V3::new(0., cos, sin));
        let joint = Pose::shift(left - right);
        assert!((pose.apply(left) - pose.then(&joint).apply(right)).size() < 1e-12);
        assert!(
            ((pose.apply(left) - pose.apply(right)).size() - (left - right).size()).abs() < 1e-12
        );
        assert!((pose.undo(pose.apply(left)) - left).size() < 1e-12);
    }
}
