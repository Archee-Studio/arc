use std::fs;
use std::path::PathBuf;
use std::process::Command;

const PART: &str = r#"arc 0.1.0

use std/hole

part part {
  base = block { length = 100 mm, width = 60 mm, height = 20 mm }
  boss = cylinder { d = 30 mm, length = 15 mm }
  join boss on base.top { at = 30 mm }
  bolts = hole { d = 8 mm, depth = 20 mm }
  join bolts in base.top { at = 80 mm, across = [-20 mm, 20 mm] }
  cad = { views = ["front", "top"] }
}
"#;

fn arc(args: &[&str]) -> (i32, String) {
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .args(args)
        .output()
        .unwrap();
    let mut text = String::from_utf8(done.stdout).unwrap();
    text.push_str(&String::from_utf8(done.stderr).unwrap());
    (done.status.code().unwrap(), text)
}

fn drawn(name: &str, kind: &str) -> (PathBuf, String, String) {
    let folder = crate::place::own(module_path!()).join(format!("page_{name}"));
    fs::create_dir_all(&folder).unwrap();
    let part = folder.join("part.arcl").to_str().unwrap().to_owned();
    fs::write(&part, PART).unwrap();
    let sheet = folder.join(format!("sheet.{kind}"));
    let sheet = sheet.to_str().unwrap().to_owned();
    let (code, said) = arc(&["render", &part, "--to", kind, "-o", &sheet]);
    assert_eq!(code, 0, "{said}");
    (folder, part, sheet)
}

#[test]
fn a_sheet_tells_its_views_and_what_a_size_measures() {
    let (_, _, sheet) = drawn("see", "dxf");
    let (code, views) = arc(&["read", &sheet, "views"]);
    assert_eq!(code, 0, "{views}");
    assert!(
        views.contains("view1") && views.contains("view2"),
        "{views}"
    );
    let (_, rows) = arc(&["read", &sheet, "view1", "--json"]);
    let rows: Vec<serde_json::Value> = serde_json::from_str(&rows).unwrap();
    let near = |value: &serde_json::Value, wanted: f64| {
        value
            .as_f64()
            .is_some_and(|own| (own - wanted).abs() < 0.01)
    };
    let hole = rows.iter().find(|row| {
        let at = &row["centre"];
        near(&at[0], 80.0) && near(&at[1], 10.0) && near(&row["radius"], 4.0)
    });
    let name = hole.unwrap()["name"].as_str().unwrap();
    let name = name.rsplit('.').next().unwrap();
    let wide = rows.iter().find(|row| row["text"] == "60").unwrap();
    assert_eq!(wide["on"], serde_json::json!(["line1", "line4"]));
    let note = rows.iter().find(|row| row["kind"] == "note").unwrap();
    assert_eq!(note["on"], serde_json::json!([name]));
    let (code, said) = arc(&["read", &sheet, "view9"]);
    assert_eq!(code, 2, "{said}");
}

#[test]
fn a_part_that_differs_is_told_what_to_move() {
    let (folder, part, sheet) = drawn("check", "dxf");
    let (code, said) = arc(&["verify", &part, "--against", &sheet]);
    assert_eq!(code, 0, "{said}");
    let wrong = folder.join("wrong.arcl");
    let wrong = wrong.to_str().unwrap();
    fs::write(wrong, PART.replace("{ at = 30 mm }", "{ at = 34 mm }")).unwrap();
    let (code, said) = arc(&["verify", wrong, "--against", &sheet]);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("boss") && said.contains("30"), "{said}");
    assert!(!said.contains("bolts"), "{said}");
}

#[test]
fn a_view_put_into_a_sheet_leaves_every_old_line() {
    let (folder, part, sheet) = drawn("put", "dxf");
    let out = folder.join("out.dxf");
    let out = out.to_str().unwrap();
    let args = ["render", &part, "--view", "left", "--into", &sheet, "-o"];
    let (code, said) = arc(&[args.as_slice(), &[out]].concat());
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("in line"), "{said}");
    let (old, new) = (
        fs::read_to_string(&sheet).unwrap(),
        fs::read_to_string(out).unwrap(),
    );
    let start = old.find("$HANDSEED").unwrap();
    let after = start + old.get(start..).unwrap().find("$INSBASE").unwrap();
    assert_eq!(old.get(..start), new.get(..start));
    let tail = old.get(after..).unwrap();
    let cut = tail.rfind("ENDSEC\r\n  0\r\nSECTION\r\n  2\r\nOBJECTS");
    let cut = cut.or_else(|| tail.rfind("ENDSEC\n  0\nSECTION\n  2\nOBJECTS"));
    let (before, behind) = tail.split_at(cut.unwrap());
    assert!(
        new.contains(before),
        "the lines before the new ones changed"
    );
    assert!(
        new.ends_with(behind),
        "the lines after the new ones changed"
    );
    let (code, said) = arc(&["verify", &part, "--against", out]);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("is the left: agrees"), "{said}");
}

#[test]
fn a_dwg_stays_a_dwg() {
    let (folder, part, sheet) = drawn("dwg", "dwg");
    let out = folder.join("out.dwg");
    let out = out.to_str().unwrap();
    let args = ["render", &part, "--view", "left", "--into", &sheet, "-o"];
    let (code, said) = arc(&[args.as_slice(), &[out]].concat());
    assert_eq!(code, 0, "{said}");
    assert!(fs::read(out).unwrap().starts_with(b"AC10"));
    let (code, said) = arc(&["verify", &part, "--against", out]);
    assert_eq!(code, 0, "{said}");
    let (code, said) = arc(&[args.as_slice(), &["out.dxf"]].concat());
    assert_eq!(code, 2, "{said}");
}

#[test]
fn a_drawing_plots_as_its_whole_sheet() {
    let (folder, _, sheet) = drawn("plot", "dxf");
    let out = folder.join("sheet.svg");
    let out = out.to_str().unwrap();
    let (code, said) = arc(&["render", &sheet, "--to", "svg", "-o", out]);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("sheet A3, A3, 420 x 297 mm"), "{said}");
    let svg = fs::read_to_string(out).unwrap();
    for word in [">SCALE<", ">2:1<", ">Ø30<", ">60<", "clipPath"] {
        assert!(svg.contains(word), "{word} missing");
    }
    let (code, said) = arc(&["render", &sheet, "--to", "png", "--view", "view1"]);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("close-up"), "{said}");
}
