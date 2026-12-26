#![cfg(test)]

use std::fs;
use std::path::Path;
use std::process::Command;

fn run(name: &str, housing: &str, args: &[&str]) -> (bool, String) {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}.arcl"));
    let text = format!(
        "arc 0.1.0\n\nuse std/casing\nuse std/gearbox\n\npart box {{\n  size = casing_size {{ {housing} }}\n  housing = split_housing {{ size = size }}\n  proof_oil = oil_choice {{ speed = 1 mps }}\n}}\n"
    );
    fs::write(&path, text).unwrap();
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .arg(args[0])
        .arg(&path)
        .args(&args[1..])
        .output()
        .unwrap();
    let said = [done.stdout, done.stderr].concat();
    (done.status.success(), String::from_utf8(said).unwrap())
}

fn pair(outside: u32, room: u32, centre: u32, inside: u32) -> String {
    format!(
        "first = {{ at = 0 mm, outside = {outside} mm, room = {} mm }}, second = {{ at = {centre} mm, outside = {outside} mm, room = {room} mm }}, inside = {inside} mm",
        room / 2
    )
}

#[test]
fn three_shifts_put_a_sight_in_place_of_the_dipstick() {
    for (name, outside, room, centre, inside) in [
        ("small", 52, 95, 100, 70),
        ("middle", 80, 140, 160, 110),
        ("large", 140, 260, 300, 200),
    ] {
        let housing = pair(outside, room, centre, inside);
        let (pass, said) = run(
            &format!("sight_{name}"),
            &format!("{housing}, shifts = 3"),
            &["verify"],
        );
        assert!(pass && said.contains(" 0 clashes"), "{name}\n{said}");
        assert!(!said.contains("touches nothing"), "{name}\n{said}");
        assert!(
            !said.contains("threaded fastener shank protrudes"),
            "{name}\n{said}"
        );
        assert!(!said.contains("does not match 3D size"), "{name}\n{said}");
        let (_, tree) = run(
            &format!("sight_{name}_tree"),
            &format!("{housing}, shifts = 3"),
            &["read", "--match", "Oil"],
        );
        assert!(tree.contains("Oil sight glass"), "{name}\n{tree}");
        assert!(!tree.contains("Oil dipstick"), "{name}\n{tree}");
    }
}

#[test]
fn fewer_shifts_keep_the_dipstick() {
    let (pass, tree) = run(
        "two_shifts",
        &format!("{}, shifts = 2", pair(80, 140, 160, 110)),
        &["read", "--match", "Oil"],
    );
    assert!(pass && tree.contains("Oil dipstick"), "{tree}");
    assert!(!tree.contains("Oil sight"), "{tree}");
}

#[test]
fn a_sight_too_close_under_the_flange_is_refused() {
    let (pass, said) = run(
        "sight_shallow",
        &format!("{}, shifts = 3", pair(52, 48, 60, 60)),
        &["verify"],
    );
    assert!(
        !pass && said.contains("too close under the flange for its sight"),
        "{said}"
    );
}
