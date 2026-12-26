use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn run(args: &[&str]) -> (i32, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_arc"))
        .args(args)
        .output()
        .unwrap();
    let text = [out.stdout, out.stderr].concat();
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&text).into_owned(),
    )
}

fn machine(name: &str) -> PathBuf {
    let dir = crate::place::own(module_path!()).join("outline").join(name);
    if dir.exists() {
        fs::remove_dir_all(&dir).unwrap();
    }
    let (code, text) = run(&["init", "--kind", "drive", dir.to_str().unwrap()]);
    assert_eq!(code, 0, "{text}");
    dir
}

fn row<'t>(text: &'t str, file: &str) -> &'t str {
    text.lines()
        .find(|line| line.starts_with(file))
        .unwrap_or_else(|| panic!("no row for {file} in:\n{text}"))
}

#[test]
fn a_folder_reads_as_a_list_of_jobs() {
    let dir = machine("jobs");
    let (code, text) = run(&["read", dir.to_str().unwrap()]);
    assert_eq!(code, 0, "{text}");
    assert!(
        row(&text, "calc/plan.arcl").contains("calculation"),
        "{text}"
    );
    assert!(row(&text, "parts/wheel.arcl").contains("part"), "{text}");
    let whole = row(&text, "drive.arcl");
    assert!(
        whole.contains("assembly") && whole.contains("calc/plan.arcl"),
        "{text}"
    );
    let (code, json) = run(&["read", dir.to_str().unwrap(), "--json"]);
    assert_eq!(code, 0, "{json}");
    assert!(
        json.contains(r#""file":"calc/plan.arcl","job":"calculation""#),
        "{json}"
    );
}

#[test]
fn sums_that_nothing_uses_are_named() {
    let dir = machine("lone");
    fs::write(
        dir.join("calc/life.arcl"),
        "arc 0.1.0\n\npart life {\n  in hours = 8000 h\n}\n",
    )
    .unwrap();
    let (_, text) = run(&["read", dir.to_str().unwrap()]);
    assert!(
        row(&text, "calc/life.arcl").contains("no file uses it"),
        "{text}"
    );
    assert!(
        !row(&text, "calc/plan.arcl").contains("no file uses it"),
        "{text}"
    );
}

#[test]
fn a_moved_file_is_found_and_a_misplaced_one_is_noted() {
    let dir = machine("moved");
    let path = dir.to_str().unwrap();
    let (code, text) = run(&["verify", path]);
    assert_eq!(code, 0, "{text}");
    assert!(!text.contains("this file has"), "{text}");

    fs::rename(dir.join("parts/wheel.arcl"), dir.join("calc/wheel.arcl")).unwrap();
    let (code, text) = run(&["verify", path]);
    assert_ne!(code, 0, "{text}");
    assert!(text.contains("it is at `use ./calc/wheel`"), "{text}");

    let whole = dir.join("drive.arcl");
    let fixed = fs::read_to_string(&whole)
        .unwrap()
        .replace("./parts/wheel", "./calc/wheel");
    fs::write(&whole, fixed).unwrap();
    let (code, text) = run(&["verify", path]);
    assert_eq!(code, 0, "a note never fails a design:\n{text}");
    assert!(
        text.contains("calc/wheel.arcl:1 wheel: this file has a body"),
        "{text}"
    );
}
