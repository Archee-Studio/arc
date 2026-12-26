use std::fs;
use std::process::Command;

use serde_json::Value;

fn run(verb: &str, name: &str, body: &str, rest: &[&str]) -> (i32, String) {
    let path = crate::place::own(module_path!()).join(format!("{name}.arcl"));
    fs::write(&path, format!("arc 0.1.0\n\npart p {{\n  {body}\n}}\n")).unwrap();
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .arg(verb)
        .arg(&path)
        .args(rest)
        .output()
        .unwrap();
    (
        done.status.code().unwrap(),
        String::from_utf8(done.stdout).unwrap(),
    )
}

const BODY: &str = "body = block { length = 9 mm, width = 9 mm, height = 9 mm }";

#[test]
fn a_record_no_engine_reads_is_not_a_pass() {
    for (record, fix) in [
        (
            "dfmm = { shop = { process = \"cnc\" } }",
            "did you mean `dfm`?",
        ),
        ("cad = { vews = [\"front\"] }", "did you mean `views`?"),
        ("cad = { views = [\"frnt\"] }", "use front, top"),
        ("cae = { lod = 3 }", "it takes frame"),
        ("dfm = { shp = 3 }", "did you mean `shop`?"),
    ] {
        let (code, text) = run("verify", "stray", &format!("{record}\n  {BODY}"), &[]);
        assert_eq!(code, 1, "{record}: {text}");
        assert!(text.contains(fix), "{record}: {text}");
    }
}

#[test]
fn records_that_are_the_designs_own_still_pass() {
    for own in [
        "spec = { views = 3, shop = 4 }",
        "cap = { at = 3 mm }\n  high = cap.at * 2",
        "cam = 20 mm",
    ] {
        let (code, text) = run("verify", "own", &format!("{own}\n  {BODY}"), &[]);
        assert_eq!(code, 0, "{own}: {text}");
        assert!(!text.contains("did you mean"), "{own}: {text}");
    }
    let body = format!("cap = {{ bore = 3 mm }}\n  {BODY}");
    let (code, text) = run("verify", "unsure", &body, &[]);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("p.cap: no engine reads it"), "{text}");
}

#[test]
fn a_pass_lists_what_was_not_tested() {
    let (code, text) = run("verify", "idle", BODY, &["std/shop.arql"]);
    assert_eq!(code, 0, "{text}");
    assert!(
        text.contains("no rule tests, 3 rules tested nothing"),
        "{text}"
    );
    assert!(text.contains("matched no `tube`"), "{text}");
    let (_, text) = run("verify", "idle_json", BODY, &["std/shop.arql", "--json"]);
    let report: Value = serde_json::from_str(&text).unwrap();
    let kinds = report["unchecked"].as_array().unwrap().iter();
    let count = |kind: &str| kinds.clone().filter(|one| one["kind"] == kind).count();
    let idle = arc::ENGINES.len();
    assert_eq!(
        (count("rule"), count("engine"), count("never")),
        (3, idle, 0)
    );
}

#[test]
fn json_stays_json_when_the_text_is_wrong() {
    for (verb, rest) in [("verify", "std/shop.arql"), ("read", "p")] {
        let (code, text) = run(verb, "broken", "a = ", &[rest, "--json"]);
        assert_eq!(code, 2, "{text}");
        let report: Value = serde_json::from_str(&text).unwrap();
        let problem = &report["problems"][0];
        assert_eq!(problem["line"], 4);
        let fix = problem["fix"].as_str().unwrap();
        assert!(fix.contains("write a number"), "{fix}");
        assert!(problem["file"].as_str().unwrap().ends_with("broken.arcl"));
    }
}

#[test]
fn a_bearing_without_a_life_is_not_called_sound() {
    let held = |more: &str| {
        let text = format!(
            "arc 0.1.0\n\nuse std/bearing\nuse std/life\n\npart p {{\n  one = bearing {{ size = \"6210\" }}\n  {more}\n}}\n"
        );
        let path = crate::place::own(module_path!()).join("held.arcl");
        fs::write(&path, text).unwrap();
        let done = Command::new(env!("CARGO_BIN_EXE_arc"))
            .arg("verify")
            .arg(&path)
            .output()
            .unwrap();
        (
            done.status.code().unwrap_or(2),
            String::from_utf8(done.stdout).unwrap(),
        )
    };
    let (bare_code, bare) = held("");
    let said = "sums: 1 still missing, so strength is not proven";
    assert!(bare.starts_with(said), "{bare}");
    assert_ne!(bare_code, 0, "{bare}");
    let gap = "  bearing life: 1 here and no `bearing_life` or `shaft_plan`\n    fix: `shaft_plan`";
    assert!(bare.contains(gap), "{bare}");
    assert!(
        bare.contains("strength not proven, no rule tests"),
        "{bare}"
    );
    let life =
        "life = bearing_life { size = \"6210\", speed = 100 rpm, radial = 1 kN, hours = 1000 h }";
    let (sound_code, sound) = held(life);
    assert_eq!(sound_code, 0, "{sound}");
    assert!(!sound.contains("not proven"), "{sound}");
}

#[test]
fn a_driven_element_without_its_sum_is_a_named_gap() {
    let gap = |name: &str, uses: &str, body: &str| {
        let text = format!("arc 0.1.0\n\n{uses}\npart {name} {{\n{body}\n}}\n");
        let path = crate::place::own(module_path!()).join(format!("{name}.arcl"));
        fs::write(&path, text).unwrap();
        let done = Command::new(env!("CARGO_BIN_EXE_arc"))
            .arg("verify")
            .arg(&path)
            .output()
            .unwrap();
        String::from_utf8([done.stdout, done.stderr].concat()).unwrap()
    };
    let ratio = "  in belt_ratio = 2.5 assumed \"usual\"\n  out = 1450 rpm / belt_ratio";
    let said = gap("mixer", "use std/belt\n", ratio);
    assert!(said.contains("belt: `belt_ratio` is a number"), "{said}");
    assert!(said.contains("fix: `v_belt {"), "{said}");
    let sum = format!(
        "{ratio}\n  belt = v_belt {{ power = 3 kW, speed = 1450 rpm, ratio = belt_ratio, hours = 1000 h }}"
    );
    let said = gap("mixer", "use std/belt\n", &sum);
    assert!(!said.contains("sums:"), "{said}");

    let hauled = "  in chain_teeth = 11\n  in chain_pull = 2 kN";
    let said = gap("hoist", "", hauled);
    assert!(!said.contains("sums:"), "{said}");
    let usual = "  link = usual_efficiency { element = \"coupling\" }";
    let said = gap("fan", "use std/efficiency\n", usual);
    assert!(said.contains("fix: `coupling_choice {"), "{said}");
}

#[test]
fn a_shaft_end_never_takes_no_side_load_in_silence() {
    let said = |body: &str| {
        let text = format!(
            "arc 0.1.0\n\nuse std/belt\nuse std/coupling\nuse std/sizing\nuse std/wormgear\n\npart press {{\n{body}\n}}\n"
        );
        let path = crate::place::own(module_path!()).join("press.arcl");
        fs::write(&path, text).unwrap();
        let done = Command::new(env!("CARGO_BIN_EXE_arc"))
            .arg("verify")
            .arg(&path)
            .output()
            .unwrap();
        let text = [done.stdout, done.stderr].concat();
        (done.status.success(), String::from_utf8(text).unwrap())
    };
    let belt = "  belt = v_belt { power = 4 kW, speed = 1430 rpm, ratio = 2.5, hours = 1000 h }";
    let worm = |more: &str| {
        format!(
            "  worm = worm_hold {{ module = 6.3 mm, teeth = 40, starts = 2, q = 12.5, torque = 600 Nm, speed = 580 rpm, hours = 12000 h{more} }}"
        )
    };
    let gap = "side load on a shaft end: `press.worm` has an end that sticks out, and its `end_pull` is 0";
    let (pass, text) = said(&worm(""));
    assert!(!pass && text.contains(gap), "{text}");
    let (pass, text) = said(&format!("  in belt_ratio = 2.5\n{}", worm("")));
    assert!(
        !pass && text.contains("`belt_ratio` pulls on a shaft"),
        "{text}"
    );
    let (pass, text) = said(&format!("{belt}\n{}", worm("")));
    assert!(
        !pass && text.contains("`press.belt` pulls on a shaft"),
        "{text}"
    );
    let (pass, text) = said(&format!("{belt}\n{}", worm(", end_pull = belt.shaft_load")));
    assert!(pass && !text.contains("side load"), "{text}");

    let shaft = |more: &str| {
        format!(
            "  push = mesh_load {{ torque = 900 Nm, pitch_d = 300 mm, driven = true, clockwise = true }}\n  plan = shaft_plan {{ inside = 140 mm, hub = 80 mm, one = push.load, torque = 900 Nm, speed = 60 rpm, hours = 20000 h{more} }}"
        )
    };
    let (_, text) = said(&shaft(", drive = \"front\""));
    assert!(text.contains("`press.plan` has an end"), "{text}");
    let two = shaft(", drive = \"front\"");
    let (pass, text) = said(&format!("  in belt_ratio = 2.5\n{}\n{two}", worm("")));
    assert!(!pass, "{text}");
    assert_eq!(
        text.matches("no shaft end takes a pull").count(),
        1,
        "{text}"
    );
    assert_eq!(
        text.matches("side load on a shaft end").count(),
        2,
        "{text}"
    );
    let joint = "  joint = coupling_choice { torque = 900 Nm, d = 60 mm, speed = 60 rpm }";
    let held = [
        shaft(""),
        shaft(", drive = \"front\", end_pull = 0 N given \"a torque arm on its own bearings\""),
        format!(
            "{joint}\n{}",
            shaft(", drive = \"front\", end_pull = joint.side")
        ),
    ];
    for body in held {
        let (pass, text) = said(&body);
        assert!(pass && !text.contains("side load"), "{text}");
    }

    let owed = "coupling: no `coupling_choice` in this design";
    let (pass, text) = said(&shaft(", drive = \"front\""));
    assert!(
        !pass && text.contains(owed) && text.contains("`arc search coupling`"),
        "{text}"
    );
    let belted = format!("{belt}\n{}", worm(", end_pull = belt.shaft_load"));
    for body in [shaft(""), belted, format!("{belt}\n{}", worm(""))] {
        let (_, text) = said(&body);
        assert!(!text.contains(owed), "{text}");
    }
}

#[test]
fn fix_gives_a_belt_pull_to_the_one_end_that_turns_at_its_speed() {
    let path = crate::place::own(module_path!()).join("belted.arcl");
    let text = "arc 0.1.0\n\nuse std/belt\nuse std/wormgear\n\npart press {\n  belt = v_belt { power = 4 kW, speed = 1450 rpm, ratio = 2.5, hours = 1000 h }\n  worm = worm_hold { module = 6.3 mm, teeth = 40, starts = 2, q = 12.5, torque = 600 Nm, speed = 580 rpm, hours = 12000 h }\n}\n";
    let run = |fix: bool| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_arc"));
        command.arg("verify").arg(&path);
        if fix {
            command.arg("--fix");
        }
        let done = command.output().unwrap();
        String::from_utf8([done.stdout, done.stderr].concat()).unwrap()
    };
    fs::write(&path, text).unwrap();
    let said = run(false);
    assert!(said.contains("`arc verify --fix` writes it"), "{said}");
    assert_eq!(fs::read_to_string(&path).unwrap(), text);
    let said = run(true);
    assert!(
        said.contains("gave `belt.shaft_load` to `press.worm.end_pull`"),
        "{said}"
    );
    let written = fs::read_to_string(&path).unwrap();
    assert!(
        written.contains("hours = 12000 h, end_pull = belt.shaft_load }"),
        "{written}"
    );
    let said = run(false);
    assert!(!said.contains("side load"), "{said}");
    let other = text.replace("speed = 580 rpm", "speed = 600 rpm");
    fs::write(&path, &other).unwrap();
    let said = run(true);
    assert!(!said.contains("gave `"), "{said}");
    assert_eq!(fs::read_to_string(&path).unwrap(), other);
}

const DATA: &str = "arc 0.1.0\n\n\
part cast_bolt_boss {\n  in d_bolt_mm: number\n  in d_boss_mm: number\n}\n\n\
part keyway_cut {\n  in b: length\n}\n\n\
part flange {\n  in t: length\n}\n\n\
part fold {\n  in radius: length\n  dfm = { process = \"bend\", radius = radius }\n}\n\n\
part sizes {\n  in d: length\n}\n\n\
part plate {\n\
  lug = cast_bolt_boss { d_bolt_mm = 10, d_boss_mm = 11 }\n\
  key = keyway_cut { b = 8 mm }\n\
  row = sizes { d = 20 mm }\n\
  bent = fold { radius = 9 mm }\n\
  rim = flange { t = 4 mm }\n\
  body = cylinder { d = row.d, length = 10 mm }\n\
}\n";

fn whole(name: &str, text: &str, rest: &[&str]) -> (i32, String) {
    let path = crate::place::own(module_path!()).join(format!("{name}.arcl"));
    fs::write(&path, text).unwrap();
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .arg("verify")
        .arg(&path)
        .args(rest)
        .output()
        .unwrap();
    let mut said = String::from_utf8(done.stdout).unwrap();
    said.push_str(&String::from_utf8(done.stderr).unwrap());
    (done.status.code().unwrap(), said)
}

#[test]
fn a_record_no_rule_reads_is_listed_with_the_file_that_reads_it() {
    let (code, text) = whole("moved_rule", DATA, &["std/spotface.arql"]);
    assert_eq!(code, 0, "{text}");
    let listed = text.split_once("not checked:\n").unwrap().1;
    let first = listed.lines().next().unwrap();
    assert!(first.contains("plate.lug: "), "{text}");
    assert!(first.contains("moved_rule.arcl:"), "{text}");
    assert!(
        first.contains("arc verify FILE std/dfm_cast.arql"),
        "{text}"
    );
    assert!(text.contains("this `keyway_cut` record"), "{text}");
    assert!(text.contains("this `flange` record"), "{text}");
    assert!(!text.contains("plate.row"), "{text}");
    assert!(!text.contains("plate.bent: "), "{text}");
    let (code, text) = whole("moved_strict", DATA, &["std/spotface.arql", "--strict"]);
    assert_eq!(code, 1, "{text}");
    let (code, text) = whole("moved_read", DATA, &["std/dfm_cast.arql"]);
    assert_eq!(code, 1, "{text}");
    assert!(!text.contains("this `cast_bolt_boss` record"), "{text}");
}

#[test]
fn idle_engines_are_counted_and_named_only_in_full() {
    let plate = "arc 0.1.0\n\npart plate {\n  body = block { length = 60 mm, width = 40 mm, height = 10 mm }\n}\n";
    let (code, text) = whole("idle_short", plate, &[]);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("engines had nothing to check"), "{text}");
    assert!(!text.contains("nesting"), "{text}");
    let (code, text) = whole("idle_full", plate, &["--full"]);
    assert_eq!(code, 0, "{text}");
    assert!(!text.contains("engines had nothing to check"), "{text}");
}
