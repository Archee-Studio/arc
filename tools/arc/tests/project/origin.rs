use std::fs;
use std::process::Command;

fn run(verb: &str, name: &str, body: &str, rest: &[&str]) -> (i32, String) {
    let path = crate::place::own(module_path!()).join(name);
    fs::write(&path, format!("arc 0.1.0\n\n{body}")).unwrap();
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .arg(verb)
        .arg(&path)
        .args(rest)
        .output()
        .unwrap();
    let text = [done.stdout, done.stderr].concat();
    (
        done.status.code().unwrap(),
        String::from_utf8(text).unwrap(),
    )
}

const STAND: &str = r#"part foot {
  in load = 9 kN assumed "nobody asked yet"
  in area = 40 mm^2
  stress = load / area
  plate = cylinder { d = 20 mm, length = 5 mm }
  check stress < 200 MPa, "too thin"
}

part stand {
  in life = 10 h assumed "a short test"
  in weight = 2 kN assumed "a person and a bag"
  in speed = 5 rpm given "the brief"
  turns = life * speed
  let half = weight / 2
  left = foot { load = half }
  right = foot { load = 3 kN given "a scale" }
  join right on left { across = 50 mm }
  check left.stress > 0 MPa
  check turns > 0 deg
  check right.stress > 0 MPa
}
"#;

#[test]
fn the_heaviest_assumption_comes_first_and_a_passed_value_wins() {
    let (code, text) = run("verify", "stand.arcl", STAND, &[]);
    assert_eq!(code, 0, "{text}");
    assert!(
        text.contains("5 checks pass; 3 rest on assumptions"),
        "{text}"
    );
    let weight = text.find("stand.weight = 2 kN: 2 checks and 3 values rest on it");
    let life = text.find("stand.life = 10 h: 1 check and 1 value rest on it");
    assert!(weight.is_some() && weight < life, "{text}");
    assert!(!text.contains("nobody asked yet"), "{text}");
    let (_, text) = run("read", "stand_read.arcl", STAND, &["left.stress"]);
    assert!(
        text.contains("rests on  stand.weight = 2 kN, assumed \"a person and a bag\""),
        "{text}"
    );
    let (_, text) = run("read", "stand_fact.arcl", STAND, &["right.stress"]);
    assert!(text.contains("given \"a scale\""), "{text}");
    assert!(!text.contains("assumed"), "{text}");
}

#[test]
fn many_values_come_from_one_call() {
    let paths = [
        "left.stress",
        "left.nothing",
        "stand.turns",
        "left.plate.mass",
    ];
    let (code, text) = run("read", "stand_many.arcl", STAND, &paths);
    assert_eq!(code, 0, "{text}");
    let lines: Vec<&str> = text.lines().collect();
    assert!(lines[0].starts_with("stand.left.stress = "), "{text}");
    assert!(lines[1].contains("has no `nothing`"), "{text}");
    assert!(text.contains("\nstand.turns = "), "{text}");
    assert!(!text.contains("rests on"), "{text}");
    let some = ["left.stress", "turns", "--why"];
    let (code, whole) = run("read", "stand_many.arcl", STAND, &some);
    assert_eq!(code, 0, "{whole}");
    let alone = some[..2].iter().map(|path| {
        let (_, text) = run("read", "stand_many.arcl", STAND, &[path]);
        text
    });
    assert_eq!(whole, alone.collect::<String>());
}

#[test]
fn a_rule_rests_on_what_it_reads_and_can_refuse_an_assumption() {
    let rule = crate::place::own(module_path!()).join("release.arql");
    let text = "arc 0.1.0\n\nrule strong {\n  for f in foot\n  check f.stress < 200 MPa\n}\n\nrule sure {\n  for s in stand\n  check s.assumed == 0\n}\n";
    fs::write(&rule, text).unwrap();
    let args = [rule.to_str().unwrap(), "--json"];
    let (code, text) = run("verify", "stand_rule.arcl", STAND, &args);
    assert_eq!(code, 1, "{text}");
    let found: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(found["rules"][0]["rests"][0], "stand.weight");
    assert_eq!(found["rules"][2]["pass"], false);
    assert_eq!(found["assumptions"][0]["checks"], 3);
}

#[test]
fn a_place_rests_on_the_sizes_that_put_it_there() {
    let body = "part rod {\n  in gap = 5 mm assumed \"room for a finger\"\n  a = cylinder { d = 9 mm, length = 9 mm }\n  b = cylinder { d = 9 mm, length = 9 mm }\n  join b on a { at = 4 mm, across = 0 * gap }\n  check gap(point(a), point(b)) > 1 mm\n}\n";
    let body = body.replace("in gap", "in room").replace("* gap", "* room");
    let (code, text) = run("verify", "rod.arcl", &body, &[]);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("1 check passes; 1 rests on"), "{text}");
}

#[test]
fn a_reason_is_needed_and_the_words_stay_free_as_names() {
    let part = |line: &str| {
        format!("part p {{\n  {line}\n  body = cylinder {{ d = 9 mm, length = 9 mm }}\n}}\n")
    };
    for line in ["in load = 3 kN assumed", "in load = 3 kN assumed \" \""] {
        let (code, text) = run("verify", "bare.arcl", &part(line), &[]);
        assert_eq!(code, 2, "{text}");
        assert!(text.contains("`assumed` needs a reason"), "{text}");
        assert!(text.contains("fix: say it in quotes: assumed \""), "{text}");
        assert!(text.contains("1 problem\n"), "{text}");
    }
    let names = part(
        "in given = 3 kN\n  assumed = given * 2\n  in measured = assumed\n  r = { given = assumed, measured = 2 }",
    );
    let (code, text) = run("verify", "names.arcl", &names, &[]);
    assert_eq!(code, 0, "{text}");
    assert!(!text.contains("assum"), "{text}");
}

#[test]
fn an_origin_needs_a_value_with_a_name() {
    for (line, message) in [
        ("in load: force given \"x\"", "has no value that is given"),
        ("r = { a = 1 given \"x\" }", "`given` cannot stand here"),
        (
            "c = cylinder { d = 9 mm, length = 9 mm } assumed \"x\"",
            "belongs to a value",
        ),
        ("r = 1 given \"x\" assumed \"y\"", "one origin"),
    ] {
        let body = format!("part p {{\n  {line}\n}}\n");
        let (code, text) = run("verify", "stray.arcl", &body, &[]);
        assert_eq!(code, 2, "{line}: {text}");
        assert!(text.contains(message), "{line}: {text}");
    }
}
