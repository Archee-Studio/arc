use std::fs;
use std::path::Path;
use std::process::Command;

fn run(folder: &Path, args: &[&str]) -> (bool, String) {
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .current_dir(folder)
        .args(args)
        .output()
        .unwrap();
    let text = [done.stdout, done.stderr].concat();
    (done.status.success(), String::from_utf8(text).unwrap())
}

fn verify(name: &str, file: &str, call: &str) -> (bool, String) {
    let folder = crate::place::own(module_path!()).join(name);
    let _gone = fs::remove_dir_all(&folder);
    fs::create_dir_all(folder.join("design")).unwrap();
    fs::write(
        folder.join("Arc.toml"),
        format!("[project]\nname = \"{name}\"\n"),
    )
    .unwrap();
    fs::write(
        folder.join("design/main.arcl"),
        format!("arc 0.1.0\n\nuse drivetrain/{file}\n\npart drive {{\n  box = {call}\n}}\n"),
    )
    .unwrap();
    let (added, said) = run(&folder, &["pack", "add", "drivetrain"]);
    assert!(added, "{said}");
    run(&folder, &["verify", "design/main.arcl"])
}

fn goes_together(name: &str, file: &str, call: &str) {
    let (pass, said) = verify(name, file, call);
    assert!(pass && said.contains(" 0 clashes"), "{call}\n{said}");
}

#[test]
fn a_one_stage_reducer_goes_together() {
    goes_together(
        "one",
        "reducer_one",
        "reducer_one_stage { power = 4 kW, speed = 1430 rpm, hours = 12000 h, module = 3 mm, teeth = 24, mate_teeth = 96, width = 60 mm }",
    );
}

#[test]
fn a_two_stage_reducer_goes_together() {
    goes_together(
        "two",
        "reducer_two",
        "reducer_two_stage { power = 3 kW, speed = 1430 rpm, hours = 5000 h, module = 3 mm, teeth = 24, mate_teeth = 96, width = 60 mm, last_module = 5 mm, last_teeth = 22, last_mate_teeth = 77, last_width = 90 mm }",
    );
}

#[test]
fn a_coaxial_reducer_goes_together() {
    goes_together(
        "coaxial",
        "reducer_coaxial",
        "reducer_coaxial_stage { power = 3 kW, speed = 1430 rpm, hours = 5000 h, module = 3 mm, teeth = 27, mate_teeth = 93, width = 50 mm, last_module = 4 mm, last_teeth = 22, last_mate_teeth = 68, last_width = 70 mm }",
    );
}
