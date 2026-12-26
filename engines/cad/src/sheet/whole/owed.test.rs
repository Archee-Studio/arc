use super::Owed;
use arc_design::{Library, design};

fn load(text: &str) -> arc_design::Node {
    let lib = Library::load("test", &|_| Some(text.to_owned())).unwrap();
    design(&lib, None).unwrap().0.root
}

#[test]
fn dry_drive_without_cavity_does_not_owe_oil_level() {
    let mut root = load(
        "arc 0.1.0\npart pulley {\n  in speed = 1 rpm\n  in torque = 1 Nm\n  body = cylinder { d = 60 mm, length = 20 mm }\n}\npart belt_drive {\n  in power = 2 kW\n  in speed = 1000 rpm\n  torque = power / speed * 1 rad\n  fast = pulley { speed = speed, torque = torque }\n  slow = pulley { speed = speed / 2, torque = torque * 2 }\n  join slow on fast.body.end\n}\n",
    );
    assert!(Owed::Medium.settle(&mut root).is_none());
}

#[test]
fn assembly_with_cavity_owes_oil_level_unless_marked_or_medium_set() {
    let base = "arc 0.1.0\npart stage {\n  in speed = 1 rpm\n  in torque = 1 Nm\n  body = block { length = 80 mm, width = 60 mm, height = 60 mm }\n  room = block { length = 40 mm, width = 40 mm, height = 40 mm, cut = true }\n  join room in body.top { centred = true, lift = -10 mm }\n}\npart drive {\n  in power = 4 kW\n  in speed = 1440 rpm\n  torque = power / speed * 1 rad\n  fast = stage { speed = speed, torque = torque }\n  slow = stage { speed = speed / 3, torque = torque * 3 }\n  join slow on fast.body.top { at = 40 mm }\n";
    let mut bare = load(&format!("{base}}}\n"));
    let gap = Owed::Medium.settle(&mut bare).unwrap();
    assert_eq!(gap.what, "no oil level marked");

    let mut with_medium = load(&format!("{base}  cad = {{ medium = false }}\n}}\n"));
    assert!(Owed::Medium.settle(&mut with_medium).is_none());
}

#[test]
fn root_assembly_wrapping_child_with_cad_medium_owes_no_oil_gap() {
    let mut root = load(
        "arc 0.1.0\npart housing {\n  cad = { medium = [{ of = \"room\", kind = \"oil\", high = -10 mm, low = -20 mm }] }\n  body = block { length = 80 mm, width = 60 mm, height = 60 mm }\n  room = block { length = 40 mm, width = 40 mm, height = 40 mm, cut = true }\n  join room in body.top { centred = true, lift = -10 mm }\n}\npart rotor {\n  in speed = 1 rpm\n  in torque = 1 Nm\n  body = cylinder { d = 30 mm, length = 20 mm }\n}\npart drive {\n  in power = 4 kW\n  in speed = 1440 rpm\n  torque = power / speed * 1 rad\n  shell = housing {}\n  fast = rotor { speed = speed, torque = torque }\n  slow = rotor { speed = speed / 2, torque = torque * 2 }\n  join fast on shell.body.top { centred = true }\n  join slow on fast.body.end\n}\n",
    );
    assert!(root.hint("cad", "medium").is_none());
    assert!(Owed::Medium.settle(&mut root).is_none());
}

#[test]
fn general_and_roughness_gaps_include_copy_pasteable_dsl_keys() {
    let mut root = load(
        "arc 0.1.0\npart plate {\n  body = block { length = 40 mm, width = 20 mm, height = 5 mm }\n  cad = {}\n}\n",
    );
    let general = Owed::General.settle(&mut root).expect("general gap");
    assert!(
        general
            .fix
            .contains("add general = \"ISO 2768-mK\" inside cad = { ... }"),
        "{}",
        general.fix
    );
    let finish = Owed::Finish.settle(&mut root).expect("finish gap");
    assert!(
        finish
            .fix
            .contains("add roughness = \"Ra 6.3\" inside cad = { ... }"),
        "{}",
        finish.fix
    );
}
