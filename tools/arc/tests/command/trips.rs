use std::fs;
use std::process::Command;

fn run_arc(dir: &std::path::Path, args: &[&str]) -> (i32, String, String) {
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    (
        done.status.code().unwrap_or(2),
        String::from_utf8(done.stdout).unwrap(),
        String::from_utf8(done.stderr).unwrap(),
    )
}

#[test]
fn list_items_on_their_own_lines_check_without_commas() {
    let dir = crate::place::own(module_path!()).join("lines");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("a.arcl"),
        "arc 0.1.0\npart a {\n  in d = 10 mm\n  body = cylinder { d = d, length = 20 mm }\n  cad = {\n    dims = [\n      { length = [\"d\"], side = \"left\" }\n      { length = [\"d\"], side = \"right\" }\n    ]\n  }\n}\n",
    )
    .unwrap();
    let (_, out, err) = run_arc(&dir, &["verify", "a.arcl", "--fast"]);
    assert!(!out.contains("separate the items"), "{out}{err}");
    assert!(!err.contains("separate the items"), "{out}{err}");
}

#[test]
fn a_missing_local_file_is_never_answered_with_a_library_name() {
    let dir = crate::place::own(module_path!()).join("local");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("a.arcl"),
        "arc 0.1.0\nuse ./design/gland\npart a {\n  body = cylinder { d = 10 mm, length = 20 mm }\n}\n",
    )
    .unwrap();
    let (_, out, err) = run_arc(&dir, &["verify", "a.arcl", "--fast"]);
    let said = format!("{out}{err}");
    assert!(said.contains("there is no file"), "{said}");
    assert!(!said.contains("did you mean `use std/"), "{said}");
    assert!(said.contains("folder of this file"), "{said}");
}

#[test]
fn a_workspace_file_gives_its_source_and_the_read_tool_prefix_is_dropped() {
    let dir = crate::place::own(module_path!()).join("source");
    fs::create_dir_all(dir.join("design")).unwrap();
    fs::write(
        dir.join("design/a.arcl"),
        "arc 0.1.0\npart a {\n  in d = 10 mm\n  body = cylinder { d = d, length = 20 mm }\n}\n",
    )
    .unwrap();
    let (code, out, err) = run_arc(
        &dir,
        &["read", "arc:design/a.arcl", "--source", "--lines", "2:3"],
    );
    assert_eq!(code, 0, "{out}{err}");
    assert!(
        out.contains("part a {") && out.contains("in d = 10 mm"),
        "{out}"
    );
    assert!(!out.contains("cylinder"), "{out}");
}

#[test]
fn a_folder_of_drawings_is_told_to_check_them_by_name() {
    let dir = crate::place::own(module_path!()).join("drawings");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("sheet.dxf"), "0\nEOF\n").unwrap();
    let (_, out, err) = run_arc(&dir, &["verify", "."]);
    let said = format!("{out}{err}");
    assert!(said.contains("holds drawings"), "{said}");
    assert!(said.contains("NAME.dxf"), "{said}");
    assert!(!said.contains("arc init"), "{said}");
}

#[test]
fn a_pick_that_finds_nothing_says_which_coordinates_it_takes() {
    let dir = crate::place::own(module_path!()).join("pick");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("a.arcl"),
        "arc 0.1.0\npart a {\n  body = cylinder { d = 10 mm, length = 20 mm }\n}\n",
    )
    .unwrap();
    let (_, out, err) = run_arc(&dir, &["pick", "a.arcl", "--at", "5000,5000"]);
    let said = format!("{out}{err}");
    assert!(said.contains("0/0 hit(s)"), "{said}");
    assert!(said.contains("sheet mm from the lower left"), "{said}");
}

#[test]
fn a_chain_beyond_the_table_is_sized_from_the_makers_data() {
    let dir = crate::place::own(module_path!()).join("chain");
    fs::create_dir_all(&dir).unwrap();
    let design = |extra: &str| {
        format!(
            "arc 0.1.0\nuse std/drive\npart a {{\n  chain = chain_drive {{ power = 9 kW, speed = 13.5 rpm, pitch = 125 mm, teeth = 11{extra} }}\n}}\n"
        )
    };
    fs::write(dir.join("bare.arcl"), design("")).unwrap();
    fs::write(
        dir.join("given.arcl"),
        design(", breaking_load = 400 kN, chain_mass = 20 kg/m, safety = 5"),
    )
    .unwrap();
    let (_, out, err) = run_arc(&dir, &["verify", "bare.arcl", "--fast"]);
    let said = format!("{out}{err}");
    assert!(
        said.contains("12.7 mm to 50.8 mm") && said.contains("breaking_load"),
        "{said}"
    );
    let (_, out, err) = run_arc(&dir, &["verify", "given.arcl", "--fast"]);
    let said = format!("{out}{err}");
    assert!(!said.contains("no row has"), "{said}");
    assert!(!said.contains("strength is not proven"), "{said}");
}
