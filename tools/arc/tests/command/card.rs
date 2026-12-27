use std::fmt::Write as _;
use std::process::Command;

fn arc(args: &[&str]) -> String {
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .args(args)
        .arg("--full")
        .output()
        .unwrap();
    assert!(done.status.success(), "{args:?}");
    String::from_utf8([done.stdout, done.stderr].concat()).unwrap()
}

#[test]
fn a_card_shows_each_input_with_its_type_and_default() {
    let card = arc(&["read", "std/worm.arcl"]);
    assert!(card.contains("worm — a worm (screw gear) in one piece with its shaft"));
    assert!(card.contains("  in    module: length; starts = 1; q = 10; length: length"));
    assert!(card.contains("  gives pitch_d, tip_d, root_d, pitch, lead, lead_angle"));
    assert!(!card.contains("cylinder { d = seat_d"));
}

#[test]
fn a_card_names_the_parts_others_join_on() {
    let card = arc(&["read", "std/gearbox.arcl"]);
    assert!(card.starts_with("use std/bearing std/bolt std/casing"));
    assert!(card.contains("  has   base: casing_base; lid: coaxial_lid;"));
    let one = arc(&["read", "std/gearbox", "split_housing"]);
    assert!(one.contains("Join a shaft on base.bore_one"));
    assert!(!one.contains("\nwindow_gasket"));
}

#[test]
fn cards_keep_every_input_in_a_quarter_of_the_text() {
    for file in [
        "gearbox",
        "worm",
        "wormgear",
        "drive",
        "accessory",
        "casing",
        "sizing",
    ] {
        let path = format!("std/{file}.arcl");
        let source = arc(&["read", &path, "--source"]);
        let card = arc(&["read", &path]);
        assert!(
            card.len() * 4 < source.len(),
            "{file}: {} of {}",
            card.len(),
            source.len()
        );
        let mut part = "";
        for line in source.lines() {
            if let Some(name) = line.strip_prefix("part ") {
                part = name.trim_end_matches(" {");
                assert!(
                    card.lines().any(|line| line.starts_with(part)),
                    "{file} {part}"
                );
            }
            let input = line
                .strip_prefix("  in ")
                .and_then(|rest| rest.split([':', ' ']).next());
            if let Some(input) = input {
                let whole = arc(&["read", &path, part]);
                assert!(whole.contains(input), "{file} {part}.{input}");
                assert!(card.contains(&format!(" {input}")), "{file} {part}.{input}");
            }
        }
    }
}

#[test]
fn the_index_has_one_line_per_library_part() {
    let index = arc(&["read", "std"]);
    assert!(index.contains("\nworm worm — a worm (screw gear) in one piece with its shaft\n"));
    assert!(index.contains("\ngearbox split_housing — a split gearbox housing (casing)"));
    assert!(index.lines().all(|line| line.len() < 200));
    let source = arc(&["read", "std/worm.arcl", "worm", "--source"]);
    assert!(source.starts_with("part worm {") && source.ends_with("}\n"));
    assert!(!source.contains("part worm_wheel"));
}

#[test]
fn a_kit_cards_each_library_part_the_design_and_its_own_files_call() {
    let dir = crate::place::own(module_path!()).join("kit");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("plan.arcl"),
        "arc 0.1.0\n\nuse std/worm\n\npart plan {\n  teeth = 40\n  w = worm { module = 6.3 mm }\n}\n",
    )
    .unwrap();
    let design = dir.join("box.arcl");
    std::fs::write(
        &design,
        "arc 0.1.0\n\nuse ./plan\nuse std/worm\n\npart box {\n  p = plan {}\n  s = worm_strength { torque = 900 Nm, speed = 1460 rpm, hours = 20000 h, module = 6.3 mm, teeth = p.teeth }\n}\n",
    )
    .unwrap();
    let kit = arc(&["read", design.to_str().unwrap(), "--kit"]);
    assert!(
        kit.contains("worm_strength std/worm: contact and bending strength"),
        "{kit}"
    );
    assert!(
        kit.contains("  needs torque Nm, speed rpm, hours h, module mm, teeth\n"),
        "{kit}"
    );
    assert!(
        kit.contains("  usual starts = 2, q = 10, shift = 0, width, "),
        "{kit}"
    );
    assert!(
        kit.contains("  e.g. worm_strength { torque = 900 Nm, speed = 1460 rpm,"),
        "{kit}"
    );
    assert!(
        kit.starts_with("worm std/worm: a worm"),
        "a part the plan calls: {kit}"
    );
    assert!(!kit.contains("\nplan "), "own parts are no library parts");
    assert!(kit.len() <= 3_000);

    let asked = arc(&["read", "std", "--kit", "worm_strength", "wormy"]);
    assert!(
        asked.contains("  e.g. worm_strength { torque = 1 Nm, speed = 1 rpm,"),
        "{asked}"
    );
    assert!(asked.contains("`wormy` is no library part"), "{asked}");
}

#[test]
fn a_long_answer_comes_short_and_names_the_file_with_all_of_it() {
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .args(["read", "std"])
        .output()
        .unwrap();
    assert!(done.status.success());
    let short = String::from_utf8(done.stdout).unwrap();
    let told = String::from_utf8(done.stderr).unwrap();
    let whole = arc(&["read", "std"]);
    assert!(short.len() <= 4 * 1024 && whole.len() > short.len());
    assert!(
        told.contains(&format!("of {} bytes", whole.len())),
        "{told}"
    );
    let path = told
        .split("all of it is in ")
        .nth(1)
        .and_then(|rest| rest.split(": ").next())
        .unwrap();
    assert_eq!(std::fs::read_to_string(path).unwrap(), whole);
}

fn bare(args: &[&str]) -> (String, String) {
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .args(args)
        .output()
        .unwrap();
    assert!(done.status.success(), "{args:?}");
    let text = |bytes| String::from_utf8(bytes).unwrap();
    (text(done.stdout), text(done.stderr))
}

#[test]
fn full_json_skill_and_a_file_are_never_cut() {
    let whole = arc(&["read", "std"]);
    assert!(whole.len() > 4 * 1024);
    for args in [
        &["read", "std", "--json"][..],
        &["verify", "tests/parts/gearbox.arcl", "--json"],
        &["--skill", "calc"],
        &["--skill", "calc", "all"],
        &["search", "--full"],
    ] {
        let (out, told) = bare(args);
        assert!(!told.contains("[arc: a short answer"), "{args:?}: {told}");
        assert!(!out.contains("lines left out here"), "{args:?}");
    }
    let (skill, _) = bare(&["--skill", "calc"]);
    assert!(skill.len() > 4 * 1024, "{}", skill.len());
    let (json, _) = bare(&["read", "std", "--json"]);
    assert!(json.len() > whole.len());
    let file = crate::place::own(module_path!()).join("card_whole.txt");
    let sent = std::fs::File::create(&file).unwrap();
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .args(["read", "std"])
        .stdout(sent)
        .output()
        .unwrap();
    assert!(done.status.success());
    assert!(
        done.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&done.stderr)
    );
    assert_eq!(std::fs::read_to_string(&file).unwrap(), whole);
}

#[test]
fn card_llm_examples_check_agent_and_diagnostics_are_never_cut() {
    let (llm, llm_err) = bare(&["read", "std", "--card", "--llm"]);
    assert!(llm.len() > 4 * 1024 && llm.len() < 8000, "{}", llm.len());
    assert!(!llm_err.contains("[arc: a short answer"), "{llm_err}");
    assert!(!llm.contains("lines left out here"), "{llm}");
    assert!(llm.contains("edition 0.2"), "{llm}");

    let (examples, ex_err) = bare(&["read", "std", "--card", "--examples"]);
    assert!(examples.len() < 4096, "{}", examples.len());
    assert!(!ex_err.contains("[arc: a short answer"), "{ex_err}");
    assert!(!examples.contains("lines left out here"), "{examples}");
    assert!(examples.contains("export seal"), "{examples}");

    let dir = crate::place::own(module_path!()).join("brief_agents");
    std::fs::create_dir_all(&dir).unwrap();
    let sample = dir.join("sample.arcl");
    std::fs::write(
        &sample,
        "arc 0.1.0\n\npart sample {\n  d = 20 mm\n  body = cylinder { d = d, length = 30 mm }\n  check d > 10 mm\n}\n",
    )
    .unwrap();
    let (agent, agent_err) = bare(&["check", "--agent", sample.to_str().unwrap()]);
    assert!(!agent_err.contains("[arc: a short answer"), "{agent_err}");
    assert!(!agent.contains("lines left out here"), "{agent}");
    assert!(agent.lines().count() < 30, "{agent}");
    assert!(agent.contains("PASS"), "{agent}");

    let mut big = String::from("arc 0.1.0\n\npart diag {\n  d = 10 mm\n");
    for i in 0..80 {
        let _written = writeln!(big, "  check c{i}: d < 5 mm");
    }
    big.push_str("  body = cylinder { d = d, length = 20 mm }\n}\n");
    let big_file = dir.join("big_diag.arcl");
    std::fs::write(&big_file, big).unwrap();
    let diag_done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .args(["verify", big_file.to_str().unwrap(), "--diagnostics"])
        .output()
        .unwrap();
    let diag_out = String::from_utf8(diag_done.stdout).unwrap();
    let diag_err = String::from_utf8(diag_done.stderr).unwrap();
    assert!(!diag_err.contains("[arc: a short answer"), "{diag_err}");
    assert!(!diag_out.contains("lines left out here"), "{diag_out}");
    assert!(diag_out.len() > 4 * 1024, "diag len={}", diag_out.len());
    let parsed: serde_json::Value = serde_json::from_str(&diag_out).unwrap();
    assert!(parsed.is_object(), "{parsed}");
}
