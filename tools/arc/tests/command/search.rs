use std::process::Command;

fn first(words: &str) -> String {
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .args(["search", words])
        .output()
        .unwrap();
    let text = String::from_utf8([done.stdout, done.stderr].concat()).unwrap();
    let mut lines = text.lines();
    let top = lines.next().unwrap_or("").to_owned();
    let rest = lines.take_while(|line| line.starts_with("    "));
    std::iter::once(top.as_str())
        .chain(rest)
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn the_best_answer_comes_first() {
    let missed: Vec<(&str, String)> = [
        ("block", "block {"),
        ("left view", "cad = { views"),
        ("title block", "cad = { title"),
        ("drawing number", "cad = { title"),
        ("sheet A3 first angle", "sheet = \"A3\""),
        (
            "rib corner bracket",
            "seats a bracket's rib in the corner of two faces",
        ),
        ("on wall.front, shelf.top", "on wall.front, shelf.top"),
        ("from = .*front", "from = wall.front"),
        ("join .* in .* {", "join pins in shelf.top"),
        ("shelf holes back 65", "back = 65 mm"),
        ("std/hole", "hole {"),
        ("flange", "flange {"),
        ("lead screw", "lead_screw { size = \"Tr20x4\""),
        ("worm line", "worm_line { housing"),
        ("worm reducer", "## Worm reducer"),
        ("power screw", "lead_screw { size = \"Tr20x4\""),
        ("trapezoidal", "{ size = \"Tr20x4\""),
        ("Tr20x4", "{ size = \"Tr20x4\""),
        ("bolt M10", "bolt {"),
        ("motor", "_motor { frame = \"80\""),
        ("electric motor 0.75 kW", "motor_rating { power = 0.75 kW"),
        ("IEC 80", "_motor { frame = \"80\""),
        ("plate bending pressure", "plate_load {"),
        ("weld stress", "weld_stress {"),
        ("gasket", "gasket\n"),
        ("ISO 2768", "ISO 2768"),
        ("surface roughness", "roughness ="),
        ("note leader", "leader ="),
        ("broken-out section", "open = [{ of"),
        ("centre lines", "centres ="),
        ("pressure vessel", "vessel_hydro_test_pressure"),
        ("shaft", "[use std/"),
        ("xylophone", "nothing fits `xylophone`"),
        ("move a label", "style = { gap = 14 mm"),
        ("move dimension text", "style = { gap = 14 mm"),
        ("text crosses a line", "style = { gap = 14 mm"),
        ("nudge one dimension", "shift = {"),
        ("oil label", "oil = { of ="),
        ("oil level label", "oil = { of ="),
        ("belt efficiency", "usual_efficiency {"),
        ("efficiency of a rolling bearing pair", "usual_efficiency {"),
        ("V belt", "v_belt {"),
        ("oil viscosity", "oil_choice {"),
        ("overload gear", "gear_peak {"),
        ("compare motors", "motor_choice {"),
        ("coupling efficiency", "usual_efficiency {"),
        ("wheel midway between its bearings", "midway"),
        ("LM = PQ", "std/midway"),
    ]
    .into_iter()
    .map(|(words, wanted)| (words, wanted, first(words)))
    .filter(|(_, wanted, text)| !text.contains(wanted))
    .map(|(words, _, text)| (words, text))
    .collect();
    assert!(missed.is_empty(), "{missed:#?}");
}

#[test]
fn a_guessed_name_gets_the_nearest_part_and_is_no_error() {
    let missed: Vec<(&str, String)> = [
        ("gear_pair", "spur gear\n"),
        ("v_belt", "belt"),
        ("roller_chain", "chain_drive {"),
        ("shrink_disc", "no ready part"),
        ("locking_assembly", "no ready part"),
        ("keyless", "press_fit"),
        ("rigid_coupling", "flange_coupling"),
        ("flexible_coupling", "jaw_coupling"),
        ("involute_spline", "no ready part"),
        ("xylophone", "nothing fits"),
    ]
    .into_iter()
    .filter_map(|(words, wanted)| {
        let done = Command::new(env!("CARGO_BIN_EXE_arc"))
            .args(["search", words])
            .output()
            .unwrap();
        let text = String::from_utf8(done.stdout).unwrap();
        (!done.status.success() || !text.contains(wanted)).then_some((words, text))
    })
    .collect();
    assert!(missed.is_empty(), "{missed:#?}");
}
