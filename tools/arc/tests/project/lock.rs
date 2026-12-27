use std::fs;
use std::process::Command;

#[test]
fn a_drifted_size_names_the_part_own_value_not_a_deeper_look_alike() {
    let dir = crate::place::own(module_path!()).join("lock");
    fs::create_dir_all(dir.join("design")).unwrap();
    fs::write(
        dir.join("design/main.arcl"),
        "arc 0.1.0\n\npart hub {\n  in centre = 30 mm\n  body = cylinder { d = 10 mm, length = centre }\n}\n\npart drive {\n  in centre = 160 mm\n  inner = hub {}\n  shaft = cylinder { d = 10 mm, length = centre }\n}\n",
    )
    .unwrap();
    fs::write(
        dir.join("design/contract.json"),
        r#"{ "version": 1, "datums": [], "fits": [], "sizes": [{ "name": "centre", "target_mm": 40.0, "tol_mm": 0.1, "part": "drive" }], "power": [] }"#,
    )
    .unwrap();
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .args(["verify", "--fast", "--json"])
        .arg(dir.join("design/main.arcl"))
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&done.stdout);
    assert!(said.contains("drifted"), "{said}");
    assert!(said.contains("got 160.000 mm"), "{said}");
}
