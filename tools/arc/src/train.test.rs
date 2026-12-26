use super::check;
use arc_design::{Design, Library, design};

fn solve(text: &str) -> Design {
    let library = Library::load("test", &|_| Some(text.to_owned()))
        .unwrap_or_else(|errs| panic!("load failed: {errs:?}"));
    design(&library, None)
        .unwrap_or_else(|errs| panic!("solve failed: {errs:?}"))
        .0
}

fn model(rows: &str) -> Design {
    let text = format!(
        "arc 0.1.0\n\npart drive {{\n  in power = 9.101 kW\n  in speed = 980 rpm\n  in ratio = 3.308\n  torque = power / speed * 1 rad\n  cad = {{ shafts = [{rows}] }}\n}}\n"
    );
    solve(&text)
}

#[test]
fn valid_stage_loss_emits_no_note() {
    let design = model(
        "{ speed = speed, torque = torque }, { speed = speed / ratio, torque = torque * ratio * 0.96 }",
    );
    assert!(check(&design).is_empty());
}

#[test]
fn zero_loss_stage_emits_one_note() {
    let design = model(
        "{ speed = speed, torque = torque }, { speed = speed / ratio, torque = torque * ratio }",
    );
    let notes = check(&design);
    assert_eq!(notes.len(), 1);
    assert!(notes[0].message.contains("shows no power loss"));
    assert!(notes[0].message.contains("9.101 kW -> 9.101 kW"));
}

#[test]
fn over_unity_stage_emits_one_note() {
    let design = model(
        "{ speed = speed, torque = torque }, { speed = speed / ratio, torque = torque * ratio * 1.05 }",
    );
    let notes = check(&design);
    assert_eq!(notes.len(), 1);
    assert!(notes[0].message.contains("exceeds input power"));
}

#[test]
fn split_power_branch_emits_no_note() {
    let design = model(
        "{ speed = speed, torque = torque }, { speed = speed / ratio, torque = torque * ratio * 0.50 }",
    );
    assert!(check(&design).is_empty());
}

#[test]
fn equal_speed_direct_coupling_emits_no_note() {
    let design = model("{ speed = speed, torque = torque }, { speed = speed, torque = torque }");
    assert!(check(&design).is_empty());
}

#[test]
fn missing_hint_emits_no_note() {
    let design = solve("arc 0.1.0\n\npart drive {\n  in power = 10 kW\n  in speed = 1000 rpm\n}\n");
    assert!(check(&design).is_empty());
}

#[test]
fn rows_wrapper_with_direct_power_flags_zero_loss() {
    let text = "arc 0.1.0\n\npart drive {\n  cad = { shafts = { rows = [{ speed = 980 rpm, power = 9.101 kW }, { speed = 296.25 rpm, power = 9.101 kW }] } }\n}\n";
    let notes = check(&solve(text));
    assert_eq!(notes.len(), 1);
    assert!(notes[0].message.contains("shows no power loss"));
}

#[test]
fn table_power_chain_flags_reversed_stage_values_and_passes_monotonic() {
    let bad = "arc 0.1.0\n\npart drive {\n  cad = { tables = [{ rows = [[\"Thông số\", \"I\", \"II\", \"III\"], [\"Công suất (kW)\", \"9,273\", \"9,508\", \"9,566\"]] }] }\n}\n";
    let notes = check(&solve(bad));
    assert_eq!(notes.len(), 2, "{notes:?}");
    assert!(notes[0].message.contains("I -> II"));
    assert!(notes[1].message.contains("II -> III"));
    assert!(notes[0].fix.contains("P_{k+1} = P_k * eta_k"));

    let good = "arc 0.1.0\n\npart drive {\n  cad = { tables = [{ rows = [[\"Stage\", \"I\", \"II\", \"III\"], [\"Power (kW)\", \"9.566\", \"9.508\", \"9.273\"]] }] }\n}\n";
    assert!(check(&solve(good)).is_empty());
}

#[test]
fn table_power_chain_rejects_small_increase_and_near_unity_reduction() {
    let bump = "arc 0.1.0\n\npart drive {\n  cad = { tables = [{ rows = [[\"Stage\", \"Motor\", \"I\"], [\"Power (kW)\", \"11.0\", \"11.05\"]] }] }\n}\n";
    let bump_notes = check(&solve(bump));
    assert_eq!(bump_notes.len(), 1, "{bump_notes:?}");
    assert!(
        bump_notes[0].message.contains("Motor -> I"),
        "{bump_notes:?}"
    );

    let high_eff = "arc 0.1.0\n\npart drive {\n  cad = { tables = [{ rows = [[\"Stage\", \"Motor\", \"I\"], [\"Speed (rpm)\", \"1450\", \"720\"], [\"Power (kW)\", \"11.0\", \"10.97\"]] }] }\n}\n";
    let eff_notes = check(&solve(high_eff));
    assert_eq!(eff_notes.len(), 1, "{eff_notes:?}");
    assert!(eff_notes[0].message.contains("99.5%"), "{eff_notes:?}");

    let valid = "arc 0.1.0\n\npart drive {\n  cad = { tables = [{ rows = [[\"Stage\", \"Motor\", \"I\"], [\"Speed (rpm)\", \"1450\", \"720\"], [\"Power (kW)\", \"11.0\", \"10.56\"]] }] }\n}\n";
    assert!(check(&solve(valid)).is_empty());
}

#[test]
fn auto_generated_shafts_reject_power_increase_and_near_unity_reduction() {
    let bad = "arc 0.1.0\n\npart motor {\n  in speed = 1450 rpm\n  in power = 11.0 kW\n  torque = power / speed * 1 rad\n}\n\npart shaft1 {\n  in speed = 720 rpm\n  in power = 11.05 kW\n  torque = power / speed * 1 rad\n}\n\npart drive {\n  m = motor {}\n  s = shaft1 {}\n}\n";
    let notes = check(&solve(bad));
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(
        notes[0].message.contains("exceeds input power"),
        "{notes:?}"
    );
    assert!(
        notes[0].message.contains("11.000 kW -> 11.050 kW"),
        "{notes:?}"
    );

    let high_eff = "arc 0.1.0\n\npart motor {\n  in speed = 1450 rpm\n  in power = 11.0 kW\n  torque = power / speed * 1 rad\n}\n\npart shaft1 {\n  in speed = 720 rpm\n  in power = 10.97 kW\n  torque = power / speed * 1 rad\n}\n\npart drive {\n  m = motor {}\n  s = shaft1 {}\n}\n";
    let eff_notes = check(&solve(high_eff));
    assert_eq!(eff_notes.len(), 1, "{eff_notes:?}");
    assert!(eff_notes[0].message.contains("99.5%"), "{eff_notes:?}");

    let disabled = "arc 0.1.0\n\npart motor {\n  in speed = 1450 rpm\n  in power = 11.0 kW\n  torque = power / speed * 1 rad\n}\n\npart shaft1 {\n  in speed = 720 rpm\n  in power = 11.05 kW\n  torque = power / speed * 1 rad\n}\n\npart drive {\n  cad = { shafts = false }\n  m = motor {}\n  s = shaft1 {}\n}\n";
    assert!(check(&solve(disabled)).is_empty());
}
