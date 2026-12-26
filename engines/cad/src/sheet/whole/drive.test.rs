use arc_design::{Design, Library, Value, design};

use super::{MONO, columns, neat, roman, shafts, table};
use crate::figure::Figure;
use crate::sheet::table::Table;
use crate::tongue::Tongue;

fn read(text: &str) -> Design {
    let library = Library::load("test", &|_| Some(text.to_owned()));
    let library = library.unwrap_or_else(|_| panic!("the test design reads"));
    design(&library, None)
        .unwrap_or_else(|_| panic!("the test design works out"))
        .0
}

#[test]
fn shafts_follow_the_design_fastest_first() {
    let text = "arc 0.1.0\n\npart step {\n  in speed = 1 rpm\n  in torque = 1 Nm\n}\n\npart drive {\n  in power = 10 kW\n  in speed = 1000 rpm\n  in ratio = 4\n  torque = power / speed * 1 rad\n  out = step { speed = speed / ratio, torque = torque * ratio * 0.96 }\n}\n";
    let found = shafts(&read(text).root);
    assert_eq!(found.len(), 2);
    let ratio = found[0].speed / found[1].speed;
    assert!((ratio - 4.0).abs() < 1e-9);
    assert!((found[1].power() / found[0].power() - 0.96).abs() < 1e-9);
    let faster = text.replace("in ratio = 4", "in ratio = 5");
    let found = shafts(&read(&faster).root);
    assert!((found[0].speed / found[1].speed - 5.0).abs() < 1e-9);
}

#[test]
fn a_torque_above_the_input_power_is_left_out() {
    let text = "arc 0.1.0\n\npart step {\n  in speed = 1 rpm\n  in torque = 1 Nm\n}\n\npart drive {\n  in power = 10 kW\n  in speed = 1000 rpm\n  torque = power / speed * 1 rad\n  wrong = step { speed = speed, torque = torque * 20 }\n  out = step { speed = speed / 2, torque = torque * 2 }\n}\n";
    assert_eq!(shafts(&read(text).root).len(), 2);
}

#[test]
fn values_keep_four_figures() {
    assert!((neat(6215.4) - 6215.0).abs() < 1e-9);
    assert!((neat(2.80584) - 2.806).abs() < 1e-9);
}

#[test]
fn columns_keep_numerals_without_motor_or_output() {
    let text = "arc 0.1.0\n\npart step {\n  in speed = 1 rpm\n  in torque = 1 Nm\n}\n\npart drive {\n  in power = 10 kW\n  in speed = 1000 rpm\n  torque = power / speed * 1 rad\n  fast = step { speed = speed, torque = torque }\n  slow = step { speed = speed / 4, torque = torque * 4 }\n}\n";
    let labels: Vec<String> = columns(&read(text).root)
        .into_iter()
        .map(|(label, _)| label)
        .collect();
    assert_eq!(labels, vec!["I", "II"]);
}

#[test]
fn columns_include_motor_and_output_records_at_the_ends() {
    let text = "arc 0.1.0\n\npart step {\n  in speed = 1 rpm\n  in torque = 1 Nm\n}\n\npart drive {\n  in power = 10 kW\n  in speed = 1000 rpm\n  torque = power / speed * 1 rad\n  motor = { speed = 1440 rpm, torque = 66 Nm }\n  output = { speed = 100 rpm, torque = 850 Nm }\n  fast = step { speed = speed, torque = torque }\n  slow = step { speed = speed / 4, torque = torque * 4 }\n}\n";
    let labels: Vec<String> = columns(&read(text).root)
        .into_iter()
        .map(|(label, _)| label)
        .collect();
    assert_eq!(labels, vec!["Motor", "I", "II", "Output"]);
}

#[test]
fn columns_pull_endpoints_from_child_drive_and_keep_monotonic_stages() {
    let text = "arc 0.1.0\n\npart drv {\n  motor = { speed = 1440 rpm, torque = 66 Nm }\n  output = { speed = 100 rpm, torque = 850 Nm }\n}\n\npart asm {\n  cad = { shafts = { rows = [{ speed = 720 rpm, torque = 128 Nm }, { speed = 240 rpm, torque = 370 Nm }, { speed = 120 rpm, torque = 710 Nm }] } }\n  drive = drv {}\n}\n";
    let labels: Vec<String> = columns(&read(text).root)
        .into_iter()
        .map(|(label, _)| label)
        .collect();
    assert_eq!(labels, vec!["Motor", "I", "II", "III", "Output"]);
}

#[test]
fn input_torque_beats_output_torque_at_input_speed() {
    let text = "arc 0.1.0\n\npart stage {\n  in speed = 1 rpm\n  in torque = 1 Nm\n  in torque_in = 1 Nm\n}\n\npart step {\n  in speed = 1 rpm\n  in torque = 1 Nm\n}\n\npart drive {\n  first = stage { speed = 570.36 rpm, torque = 2002.06 Nm, torque_in = 197 Nm }\n  second = step { speed = 45.63 rpm, torque = 2002.06 Nm }\n  third = step { speed = 13.86 rpm, torque = 6215 Nm }\n}\n";
    let found = shafts(&read(text).root);
    assert_eq!(found.len(), 3);
    let nm = arc_syntax::unit("Nm").map_or(1.0, |u| u.factor);
    let kw = arc_syntax::unit("kW").map_or(1.0, |u| u.factor);
    assert!((found[0].torque / nm - 197.0).abs() < 1e-6);
    let p0 = found[0].power() / kw;
    assert!(p0 > 10.0 && p0 < 15.0, "p0={p0}");
    assert!(found[0].power() >= found[1].power());
}

#[test]
fn columns_label_motor_and_output_child_nodes_without_duplicates() {
    let text = "arc 0.1.0\n\npart step {\n  in speed = 1 rpm\n  in torque = 1 Nm\n}\n\npart drive {\n  in power = 10 kW\n  in speed = 1000 rpm\n  torque = power / speed * 1 rad\n  motor = step { speed = speed, torque = torque }\n  mid = step { speed = speed / 2, torque = torque * 2 }\n  output = step { speed = speed / 4, torque = torque * 4 }\n}\n";
    let labels: Vec<String> = columns(&read(text).root)
        .into_iter()
        .map(|(label, _)| label)
        .collect();
    assert_eq!(labels, vec!["Motor", "I", "Output"]);
}

#[test]
fn four_stage_drive_prefers_monotonic_operating_torque_over_inflated_candidates() {
    let text = "arc 0.1.0\n\npart stage {\n  in speed = 1 rpm\n  in torque = 1 Nm\n  in torque_in = 0 Nm\n}\n\npart drive {\n  in power = 10 kW\n  s0 = stage { speed = 1455 rpm, torque = 60.86 Nm }\n  s1_hot = stage { speed = 561.4 rpm, torque = 152 Nm, torque_in = 170 Nm }\n  s2 = stage { speed = 44.92 rpm, torque = 1850 Nm }\n  s2_peak = stage { speed = 44.92 rpm, torque = 2200 Nm }\n  s3 = stage { speed = 13.9 rpm, torque = 5700 Nm }\n}\n";
    let found = shafts(&read(text).root);
    assert_eq!(found.len(), 4);
    for pair in found.windows(2) {
        assert!(
            pair[1].power() <= pair[0].power() * MONO,
            "power increased: {} -> {}",
            pair[0].power(),
            pair[1].power()
        );
    }
    let nm = arc_syntax::unit("Nm").map_or(1.0, |u| u.factor);
    assert!((found[1].torque / nm - 152.0).abs() < 1e-6);
    assert!((found[2].torque / nm - 1850.0).abs() < 1e-6);
}

#[test]
fn roman_formats_beyond_eight_stages_and_derives_endpoint_labels() {
    assert_eq!(roman(1), "I");
    assert_eq!(roman(8), "VIII");
    assert_eq!(roman(9), "IX");
    assert_eq!(roman(12), "XII");
    assert_eq!(roman(14), "XIV");
    let text = "arc 0.1.0\n\npart step {\n  in speed = 1 rpm\n  in torque = 1 Nm\n}\n\npart drive {\n  in power = 10 kW\n  in speed = 1000 rpm\n  torque = power / speed * 1 rad\n  input = step { speed = speed, torque = torque }\n  load = step { speed = speed / 2, torque = torque * 2 }\n}\n";
    let labels: Vec<String> = columns(&read(text).root)
        .into_iter()
        .map(|(label, _)| label)
        .collect();
    assert_eq!(labels, vec!["Input", "Load"]);
}

#[test]
fn vietnamese_power_table_translates_all_endpoint_and_row_headers() {
    let text = "arc 0.1.0\n\npart step {\n  in speed = 1 rpm\n  in torque = 1 Nm\n}\n\npart drive {\n  cad = { language = \"vi\" }\n  in power = 10 kW\n  in speed = 1000 rpm\n  torque = power / speed * 1 rad\n  motor = step { speed = speed, torque = torque }\n  mid = step { speed = speed / 2, torque = torque * 2 }\n  load = step { speed = speed / 4, torque = torque * 4 }\n}\n";
    let root = read(text).root;
    let tongue = Tongue::of(&root);
    let cols = columns(&root);
    let raw = table(&cols, &Value::Record(Vec::new()), Figure::of(&root));
    let mut wrong = Vec::new();
    let known = |_: &str| None;
    let built = Table::read(&raw, (&known, tongue), &mut wrong);
    assert!(wrong.is_empty(), "{wrong:?}");
    assert_eq!(built.title.as_deref(), Some("Đặc tính kỹ thuật"));
    let mut items = Vec::new();
    built.lay().draw(crate::flat::P2::default(), &mut items);
    let mut texts = Vec::new();
    fn collect_words(items: &[crate::paper::Item], out: &mut Vec<String>) {
        for item in items {
            match item {
                crate::paper::Item::Words(words) => out.push(words.text.clone()),
                crate::paper::Item::Sign(sign) => collect_words(&sign.parts, out),
                _ => {}
            }
        }
    }
    collect_words(&items, &mut texts);
    for forbidden in [
        "Load", "Motor", "Input", "Output", "Power", "Ratio", "Speed", "Torque",
    ] {
        assert!(
            !texts.iter().any(|word| word == forbidden),
            "untranslated header `{forbidden}` in {texts:?}"
        );
    }
    for expected in [
        "Động cơ",
        "I",
        "Tải",
        "Công suất",
        "Tỷ số truyền",
        "Số vòng quay",
        "Mômen xoắn",
    ] {
        assert!(
            texts.iter().any(|word| word == expected),
            "missing `{expected}` in {texts:?}"
        );
    }
    assert_eq!(tongue.say("Input"), "Đầu vào");
    assert_eq!(tongue.say("Output"), "Đầu ra");
    assert_eq!(tongue.say("Load"), "Tải");
    assert_eq!(tongue.say("Motor"), "Động cơ");
    assert_eq!(tongue.say("Engine"), "Động cơ");
    assert_eq!(tongue.say("Work"), "Công tác");
    assert_eq!(tongue.say("Machine"), "Máy công tác");
    assert_eq!(tongue.say("Driven"), "Bị dẫn");
    assert_eq!(tongue.say("Prime"), "Nguồn dẫn");
}

#[test]
fn motor_fact_with_rated_power_labels_matching_first_shaft_without_duplicating() {
    let text = "arc 0.1.0\n\npart step {\n  in speed = 1 rpm\n  in torque = 1 Nm\n}\n\npart drive {\n  cad = { language = \"vi\" }\n  motor = { rated = 15 kW, speed = 2914 rpm }\n  belt = step { speed = 2914 rpm, torque = 39.33 Nm }\n  worm = step { speed = 816 rpm, torque = 135 Nm }\n  work = step { speed = 20.4 rpm, torque = 4200 Nm }\n}\n";
    let root = read(text).root;
    let cols = columns(&root);
    let labels: Vec<String> = cols.iter().map(|(label, _)| label.clone()).collect();
    assert_eq!(labels, vec!["Motor", "I", "Work"]);
    let nm = arc_syntax::unit("Nm").map_or(1.0, |u| u.factor);
    assert!((cols[0].1.torque / nm - 39.33).abs() < 1e-6);
    let tongue = Tongue::of(&root);
    assert_eq!(tongue.say(&labels[0]), "Động cơ");
}

#[test]
fn nested_sums_motor_labels_first_column_and_strict_mono_rejects_11_05_after_11() {
    let text = "arc 0.1.0\n\npart plan {\n  motor = { rated = 11 kW, speed = 1460 rpm }\n}\n\npart stage {\n  in speed = 1 rpm\n  in torque = 1 Nm\n}\n\npart drive {\n  cad = { language = \"vi\" }\n  sums = plan {}\n  in power = 11 kW\n  s0 = stage { speed = 1460 rpm, torque = 71.946 Nm }\n  s1_high = stage { speed = 730 rpm, torque = 144.54 Nm }\n  s1_ok = stage { speed = 730 rpm, torque = 140.0 Nm }\n  s2 = stage { speed = 120 rpm, torque = 820.0 Nm }\n}\n";
    let root = read(text).root;
    let found = shafts(&root);
    assert_eq!(found.len(), 3);
    let kw = arc_syntax::unit("kW").map_or(1.0, |u| u.factor);
    let p0 = found[0].power() / kw;
    let p1 = found[1].power() / kw;
    assert!(
        p1 <= p0 * 0.999,
        "expected strict non-increasing power across reduction step, got {p0:.4} -> {p1:.4} kW"
    );
    let cols = columns(&root);
    let labels: Vec<String> = cols.iter().map(|(label, _)| label.clone()).collect();
    assert_eq!(labels, vec!["Motor", "I", "II"]);
    assert_eq!(Tongue::of(&root).say(&labels[0]), "Động cơ");
}
