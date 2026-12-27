use std::fmt::Write as _;

use arc_design::{Design, Library, Node, Parsed, Value, bundled_parsed, design};

const MAIN: &str = "main.arcl";
const STACK: usize = 64 << 20;

fn worked(text: &str) -> Design {
    std::thread::scope(|scope| {
        let deep = std::thread::Builder::new().stack_size(STACK);
        let run = deep.spawn_scoped(scope, || solved(text));
        run.unwrap().join().unwrap()
    })
}

fn solved(text: &str) -> Design {
    let read = |path: &str| {
        if path == MAIN {
            return Some(Parsed::new(path, text));
        }
        bundled_parsed(path)
    };
    let (library, reports) = Library::open(MAIN, &read);
    assert!(reports.is_empty(), "{reports:?}");
    design(&library, None).unwrap().0
}

fn node<'d>(design: &'d Design, path: &str) -> &'d Node {
    design
        .root
        .walk()
        .find(|node| node.path == path)
        .unwrap_or_else(|| panic!("no {path}"))
}

fn num(node: &Node, name: &str) -> f64 {
    match node.fact(name) {
        Some(Value::Number(size)) => size.base,
        other => panic!("{} {name}: {other:?}", node.path),
    }
}

fn text(node: &Node, name: &str) -> String {
    match node.fact(name) {
        Some(Value::Text(s)) => s.clone(),
        other => panic!("{} {name}: {other:?}", node.path),
    }
}

fn flag(node: &Node, name: &str) -> bool {
    match node.fact(name) {
        Some(Value::Flag(b)) => *b,
        other => panic!("{} {name}: {other:?}", node.path),
    }
}

fn record_text(node: &Node, rec: &str, field: &str) -> String {
    match node.fact(rec) {
        Some(Value::Record(fields)) => match fields.iter().find(|(k, _)| k == field) {
            Some((_, Value::Text(s))) => s.clone(),
            other => panic!("{} {rec}.{field}: {other:?}", node.path),
        },
        other => panic!("{} {rec}: {other:?}", node.path),
    }
}

#[test]
fn bearing_choice_finds_6320_to_6324_on_large_seats() {
    let cases = [
        (100, 150, 27000, 100, 12700, "6320"),
        (110, 150, 27000, 100, 12700, "6222"),
        (110, 150, 30000, 100, 12700, "6322"),
        (114, 150, 33000, 100, 12700, "6324"),
        (120, 150, 33000, 100, 12700, "6324"),
        (114, 150, 45000, 100, 12700, "30224"),
    ];
    let mut body = String::from("arc 0.1.0\n\nuse std/choice\n\npart cell {\n");
    for (idx, (least, most, load, rpm, hours, _want)) in cases.iter().enumerate() {
        writeln!(
            body,
            "  c{idx} = bearing_choice {{ least = {least} mm, most = {most} mm, first = {load} N, second = {load} N, speed = {rpm} rpm, hours = {hours} h }}"
        ).unwrap();
    }
    body.push_str("}\n");
    let got = worked(&body);
    for (idx, (least, most, _load, _rpm, _hours, want)) in cases.iter().enumerate() {
        let pick = node(&got, &format!("cell.c{idx}"));
        let name = text(pick, "name");
        let bore_mm = num(pick, "d");
        let why = text(pick, "why");
        assert!(
            flag(pick, "holds"),
            "c{idx}: expected holds=true, why={why}"
        );
        assert_eq!(
            name, *want,
            "c{idx} (least={least}, most={most}): why={why}"
        );
        assert!(
            bore_mm >= f64::from(*least) - 1e-6,
            "c{idx}: bore {bore_mm} < {least}"
        );
        assert!(
            bore_mm <= f64::from(*most) + 1e-6,
            "c{idx}: bore {bore_mm} > {most}"
        );
        assert!(
            why.contains("is the first that lasts"),
            "c{idx}: unexpected why={why}"
        );
    }

    let mut sweep = String::from("arc 0.1.0\n\nuse std/choice\n\npart sweep {\n");
    let mut count = 0;
    for kind in ["auto", "ball", "taper"] {
        for least in (20..=150).step_by(5) {
            writeln!(
                sweep,
                "  s{count} = bearing_choice {{ least = {least} mm, most = 200 mm, first = 5000 N, second = 5000 N, speed = 100 rpm, hours = 10000 h, kind = \"{kind}\", trial = true }}"
            ).unwrap();
            count += 1;
        }
    }
    sweep.push_str("}\n");
    let swept = worked(&sweep);
    for idx in 0..count {
        let pick = node(&swept, &format!("sweep.s{idx}"));
        assert!(!text(pick, "name").is_empty(), "sweep.s{idx} empty name");
        assert!(num(pick, "d") > 0.0, "sweep.s{idx} non-positive bore");
    }
}

#[test]
fn bearing_choice_why_truth_table() {
    let src = "\
arc 0.1.0

use std/choice

part truth {
  ok = bearing_choice { least = 114 mm, most = 150 mm, first = 15000 N, second = 15000 N, speed = 100 rpm, hours = 12700 h, size = \"6324\", trial = true }
  too_small = bearing_choice { least = 114 mm, most = 150 mm, first = 10000 N, second = 10000 N, speed = 100 rpm, hours = 12700 h, size = \"6318\", trial = true }
  too_big = bearing_choice { least = 114 mm, most = 100 mm, first = 10000 N, second = 10000 N, speed = 100 rpm, hours = 12700 h, size = \"6324\", trial = true }
  static_fail = bearing_choice { least = 40 mm, most = 100 mm, first = 1000 N, second = 1000 N, speed = 100 rpm, hours = 1000 h, peak = 30, size = \"6208\", trial = true }
  life_fail = bearing_choice { least = 40 mm, most = 100 mm, first = 5000 N, second = 5000 N, speed = 1000 rpm, hours = 50000 h, peak = 1, size = \"6208\", trial = true }
}
";
    let got = worked(src);

    let ok = node(&got, "truth.ok");
    assert!(flag(ok, "holds"));
    assert!(text(ok, "why").contains("is the first that lasts"));

    let small = node(&got, "truth.too_small");
    assert!(!flag(small, "holds"));
    assert!(num(small, "life") >= num(small, "hours"));
    let small_why = text(small, "why");
    assert!(
        small_why.contains("is smaller than the 114 mm seat needed"),
        "{small_why}"
    );
    assert!(!small_why.contains("is too weak"), "{small_why}");

    let big = node(&got, "truth.too_big");
    assert!(!flag(big, "holds"));
    assert!(num(big, "life") >= num(big, "hours"));
    let big_why = text(big, "why");
    assert!(
        big_why.contains("exceeds the 100 mm space limit"),
        "{big_why}"
    );
    assert!(!big_why.contains("is too weak"), "{big_why}");

    let static_fail = node(&got, "truth.static_fail");
    assert!(!flag(static_fail, "holds"));
    assert!(num(static_fail, "life") >= num(static_fail, "hours"));
    let static_why = text(static_fail, "why");
    assert!(
        static_why.contains("fails static load rating"),
        "{static_why}"
    );
    assert!(!static_why.contains("is too weak"), "{static_why}");

    let life_fail = node(&got, "truth.life_fail");
    assert!(!flag(life_fail, "holds"));
    assert!(num(life_fail, "life") < num(life_fail, "hours"));
    let life_why = text(life_fail, "why");
    assert!(life_why.contains("is too weak on life:"), "{life_why}");
}

#[test]
fn shaft_plan_heavy_output_end_selects_valid_iso14_spline() {
    let src = "\
arc 0.1.0

use std/choice
use std/sizing

part heavy {
  push = mesh_load { torque = 18000 Nm, pitch_d = 600 mm, driven = true, clockwise = true }
  plan = shaft_plan { inside = 180 mm, hub = 120 mm, one = push.load, torque = 18000 Nm, speed = 40 rpm, hours = 12000 h, drive = \"front\", end_d = 100 mm, form = \"spline\" }
  big = seat_choice { least = 105 mm, length = 120 mm, torque = 22000 Nm, most = 130 mm, form = \"spline\", press = false }
}
";
    let got = worked(src);
    let plan = node(&got, "heavy.plan");
    let end_spline = record_text(plan, "sized", "end_spline");
    assert!(!end_spline.is_empty(), "expected non-empty end_spline");
    assert!(
        ["10x102x112", "10x112x125"].contains(&end_spline.as_str()),
        "unexpected end_spline: {end_spline}"
    );
    let big = node(&got, "heavy.big");
    assert_eq!(text(big, "spline"), "10x112x125");
    assert!((num(big, "size") - 125.0).abs() < 1e-6);
    assert!(flag(big, "holds"));
}

#[test]
fn a_seat_asked_for_is_kept_or_refused() {
    let got = worked(
        "arc 0.1.0

use std/choice

part cell {
  thin = seat_choice { least = 85 mm, length = 140 mm, torque = 9000 Nm, d = 90 mm, press = false }
  keyed = seat_choice { least = 40 mm, length = 80 mm, torque = 300 Nm, d = 45 mm }
  keys = seat_choice { least = 30 mm, length = 60 mm, torque = 1000 Nm, d = 40 mm, keys = 2, trial = true }
}
",
    );
    let failed = |path: &str| {
        let checks = got.checks.iter();
        let bad = checks.filter(|check| check.path == path && !check.pass);
        bad.map(|check| check.test.clone()).collect::<Vec<_>>()
    };
    let thin = node(&got, "cell.thin");
    assert!((num(thin, "size") - 90.0).abs() > 1.0);
    assert_eq!(failed("cell.thin"), ["trial or d == 0 mm or size == d"]);
    assert!((num(node(&got, "cell.keyed"), "size") - 45.0).abs() < 1e-9);
    assert!(failed("cell.keyed").is_empty());
    assert!(failed("cell.keys").is_empty());
}

#[test]
fn a_reason_gives_the_life_the_sum_gives() {
    let got = worked(
        "arc 0.1.0

use std/belt
use std/choice

part cell {
  belts = v_belt { power = 7.5 kW, speed = 1460 rpm, ratio = 2.5, hours = 9000 h, change = 1500 h }
  pair = bearing_choice { least = 40 mm, first = 4 kN, second = 3 kN, speed = 300 rpm, hours = 12345 h }
}
",
    );
    let hours = |node: &Node| (num(node, "life") / 3600.0).round();
    let belts = node(&got, "cell.belts");
    let life = hours(node(&got, "cell.belts.life"));
    let why = text(belts, "why");
    assert!(
        why.contains(&format!("belt life {life} h of 1500 h")),
        "{why}"
    );
    let pair = node(&got, "cell.pair");
    let why = text(pair, "why");
    assert!(
        why.contains(&format!("{} h of 12345 h", hours(pair))),
        "{why}"
    );
}
