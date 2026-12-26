use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

fn write_arcl(name: &str, text: &str) -> PathBuf {
    let dir = crate::place::own(module_path!()).join(name);
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{name}.arcl"));
    fs::write(&path, text).unwrap();
    path
}

fn verify(path: &Path, extra: &[&str]) -> (i32, String) {
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .arg("verify")
        .arg(path)
        .args(extra)
        .output()
        .unwrap();
    (
        done.status.code().unwrap_or(2),
        String::from_utf8(done.stdout).unwrap(),
    )
}

#[test]
fn sealed_assembly_emits_witness_in_text_and_json_only_fail() {
    let path = write_arcl(
        "sealed_witness",
        "arc 0.1.0

part shell {
  outer = block { length = 40 mm, width = 40 mm, height = 40 mm }
  inner = block { length = 24 mm, width = 24 mm, height = 24 mm, cut = true }
  join inner in outer.top { centred = true, lift = -8 mm }
}

part core {
  body = cylinder { d = 14 mm, length = 14 mm }
}

part sealed {
  shell = shell {}
  core = core {}
  join core in shell.outer.top { centred = true, lift = -13 mm }
}
",
    );

    let (code, text) = verify(&path, &[]);
    assert_eq!(code, 1, "{text}");
    assert!(
        text.contains("trapped inside sealed.shell on all 6 axes"),
        "{text}"
    );
    assert!(
        text.contains("easiest +x")
            || text.contains("easiest -x")
            || text.contains("easiest +y")
            || text.contains("easiest -y")
            || text.contains("easiest +z")
            || text.contains("easiest -z"),
        "{text}"
    );
    assert!(text.contains("overlap "), "{text}");
    assert!(text.contains(" mm"), "{text}");
    assert!(text.contains("fix: "), "{text}");

    let (code, json_fail_text) = verify(&path, &["--json", "--only", "fail"]);
    assert_eq!(code, 1, "{json_fail_text}");
    let json_fail: Value = serde_json::from_str(&json_fail_text).unwrap();
    assert_eq!(json_fail["pass"], false, "{json_fail}");
    let problems = json_fail["problems"].as_array().unwrap();
    let asm = problems
        .iter()
        .find(|p| p["cause"] == "assembly")
        .unwrap_or_else(|| panic!("missing assembly problem: {json_fail}"));
    let msg = asm["message"].as_str().unwrap();
    let fix = asm["fix"].as_str().unwrap();
    assert!(
        msg.contains("trapped inside sealed.shell on all 6 axes"),
        "{msg}"
    );
    assert!(msg.contains("sealed.shell (overlap "), "{msg}");
    assert!(msg.contains(" mm"), "{msg}");
    assert!(fix.contains("sealed.shell"), "{fix}");
    assert!(fix.contains("sealed.core"), "{fix}");
    assert!(fix.contains(" mm"), "{fix}");

    let (code, full_text) = verify(&path, &["--json"]);
    assert_eq!(code, 1, "{full_text}");
    let full: Value = serde_json::from_str(&full_text).unwrap();
    let witnesses = full["stuck_witnesses"].as_array().unwrap();
    let core = witnesses
        .iter()
        .find(|w| w["part"] == "sealed.core")
        .unwrap_or_else(|| panic!("missing core witness: {full}"));
    assert_eq!(core["is_sealed_cavity"], true, "{core}");
    assert_eq!(core["enclosing_body"], "sealed.shell", "{core}");
    assert!(core["overlap_mm"].as_f64().unwrap() > 0.0, "{core}");
    assert_eq!(core["blockers"][0]["body"], "sealed.shell", "{core}");
}

#[test]
fn blocked_overhang_emits_axis_blocker_overlap_and_fix() {
    let path = write_arcl(
        "blocked_overhang",
        "arc 0.1.0

part bracket {
  plate = block { length = 40 mm, width = 40 mm, height = 20 mm }
  post = block { length = 10 mm, width = 40 mm, height = 25 mm }
  roof = block { length = 40 mm, width = 40 mm, height = 10 mm }
  join post on plate.top { left = 0 mm, centred = true }
  join roof on post.top { left = 0 mm, centred = true }
  bore = cylinder { d = 10 mm, length = 22 mm, cut = true }
  join bore in plate.top { left = 25 mm, centred = true }
}

part pin {
  head = cylinder { d = 16 mm, length = 6 mm }
  shank = cylinder { d = 8 mm, length = 50 mm }
  join shank on head.end { centred = true }
}

part overhang {
  bracket = bracket {}
  pin = pin {}
  join pin.head in bracket.plate.top { left = 25 mm, centred = true, lift = 6.1 mm }
}
",
    );

    let (code, text) = verify(&path, &[]);
    assert_eq!(code, 1, "{text}");
    assert!(
        text.contains(
            "easiest +y blocked by overhang.bracket (overlap 23.0 mm; x 23.0 mm, z 26.1 mm)"
        ),
        "{text}"
    );
    assert!(text.contains("fix: "), "{text}");
    assert!(!text.contains("trapped inside"), "{text}");

    let (code, json_fail_text) = verify(&path, &["--json", "--only", "fail"]);
    assert_eq!(code, 1, "{json_fail_text}");
    let json_fail: Value = serde_json::from_str(&json_fail_text).unwrap();
    let asm = json_fail["problems"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["cause"] == "assembly")
        .unwrap_or_else(|| panic!("missing assembly problem: {json_fail}"));
    let msg = asm["message"].as_str().unwrap();
    let fix = asm["fix"].as_str().unwrap();
    assert!(
        msg.contains(
            "easiest +y blocked by overhang.bracket (overlap 23.0 mm; x 23.0 mm, z 26.1 mm)"
        ),
        "{msg}"
    );
    assert!(fix.contains("overhang.bracket"), "{fix}");
    assert!(fix.contains("`+y`"), "{fix}");
    assert!(fix.contains("23.0 mm"), "{fix}");
    assert!(!msg.contains("trapped inside"), "{msg}");
}

#[test]
fn hollow_open_top_shell_and_bore_do_not_report_sealed_cavity() {
    let open_top = write_arcl(
        "open_top_shell",
        "arc 0.1.0

part shell {
  outer = block { length = 40 mm, width = 40 mm, height = 40 mm }
  inner = block { length = 24 mm, width = 24 mm, height = 34 mm, cut = true }
  join inner in outer.top { centred = true, lift = 0 mm }
}

part core {
  body = cylinder { d = 14 mm, length = 14 mm }
}

part open_box {
  shell = shell {}
  core = core {}
  join core in shell.outer.top { centred = true, lift = -18 mm }
}
",
    );
    let (code, text) = verify(&open_top, &[]);
    assert_eq!(code, 0, "{text}");
    assert!(!text.contains("trapped inside"), "{text}");

    let bore = write_arcl(
        "open_bore",
        "arc 0.1.0

part housing {
  body = tube { d = 40 mm, bore = 16 mm, length = 30 mm }
}

part pin {
  body = cylinder { d = 14 mm, length = 20 mm }
}

part bore_assy {
  housing = housing {}
  pin = pin {}
  join pin in housing.body.start { centred = true, lift = -5 mm }
}
",
    );
    let (code, text) = verify(&bore, &[]);
    assert_eq!(code, 0, "{text}");
    assert!(!text.contains("trapped inside"), "{text}");
}
