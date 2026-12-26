use std::fs;
use std::process::Command;

fn package(name: &str, rule: &str) -> (bool, std::path::PathBuf) {
    let home = crate::place::own(module_path!()).join(format!("quote_{name}"));
    let _gone = fs::remove_dir_all(&home);
    fs::create_dir_all(&home).unwrap();
    let file = home.join("plate.arcl");
    let text = format!(
        "arc 0.1.0\n\npart plate {{\n  material = \"C45\"\n  body = block {{ length = 100 mm, width = 50 mm, height = 10 mm }}\n  check {rule}, \"too long\"\n}}\n"
    );
    fs::write(&file, text).unwrap();
    let to = home.join("out");
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .args(["render".as_ref(), file.as_os_str()])
        .args(["--package", "--quantity", "4", "-o"])
        .arg(&to)
        .output()
        .unwrap();
    (done.status.success(), to)
}

#[test]
fn a_workshop_gets_files_only_of_a_design_that_passes() {
    let (done, to) = package("good", "body.length < 200 mm");
    assert!(done);
    let list = fs::read_to_string(to.join("parts.csv")).unwrap();
    assert!(list.contains("plate,1,4,C45"), "{list}");
    for end in ["pdf", "dxf", "step"] {
        assert!(
            to.join(format!("drawings/01_plate.{end}")).is_file(),
            "{end}"
        );
    }

    let (done, to) = package("bad", "body.length < 50 mm");
    assert!(!done);
    assert!(!to.exists());
}
