use std::process::Command;

fn run(name: &str, verb: &str, body: &str) -> String {
    let folder = crate::place::own(module_path!()).join(format!("told_{name}"));
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("a.arcl");
    let text = format!("arc 0.1.0\n\nuse std/hole\n\npart a {{\n{body}\n}}\n");
    std::fs::write(&file, text).unwrap();
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .arg(verb)
        .arg(&file)
        .output()
        .unwrap();
    String::from_utf8([done.stdout, done.stderr].concat()).unwrap()
}

const WALL: &str = r#"  wall = block { length = 160 mm, width = 10 mm, height = 150 mm }
  shelf = block { length = 160 mm, width = 90 mm, height = 10 mm }
  join shelf on wall.front { bottom = 0 mm }
  rib = extrude { length = 8 mm, view = "left", outline = [[0 mm, 0 mm], [60 mm, 0 mm], [0 mm, 60 mm]] }
"#;

const PLATE: &str = "  plate = block { length = 120 mm, width = 80 mm, height = 12 mm }
  boss = block { length = 30 mm, width = 30 mm, height = 25 mm }
";

#[test]
fn a_misplaced_solid_is_given_away_by_the_words() {
    for (name, body, place, wanted) in [
        (
            "gap",
            WALL,
            "join rib on shelf.top { centred = true, back = 20 mm }",
            "rib: touches shelf.top; 20 mm clear of wall.front;",
        ),
        (
            "high",
            WALL,
            "join rib on wall.front { centred = true }",
            "rib: touches wall.front; 35 mm clear of shelf.top;",
        ),
        (
            "under",
            PLATE,
            "join boss on plate.bottom { centred = true }",
            "boss: touches plate.bottom;",
        ),
        (
            "sunk",
            PLATE,
            "join boss on plate.top { centred = true, lift = -8 mm }",
            "boss: shares space with plate;",
        ),
        (
            "aside",
            PLATE,
            "join boss on plate.top { centred = true, left = 42 mm }",
            "3 mm toward the left from the middle of plate",
        ),
        (
            "afloat",
            PLATE,
            "join boss on plate.top { centred = true, lift = 6 mm }",
            "6 mm clear of plate.top; 30 left to right, 30 front to back, 25 high; `join boss on plate.top { lift = 6 mm, centred = true }`",
        ),
    ] {
        let text = run(name, "read", &format!("{body}  {place}"));
        assert!(text.contains(wanted), "{wanted}\n{text}");
        assert!(!text.contains("fills x"), "{text}");
    }
}

#[test]
fn a_stated_join_without_contact_fails_and_a_near_miss_is_noted() {
    for (name, body, place, pass, wanted) in [
        (
            "lost",
            WALL,
            "join rib on wall { left = 76 mm, bottom = 10 mm, back = 30 mm }",
            false,
            "`rib` is joined on `wall` but does not touch it: 20 mm clear of wall.front",
        ),
        (
            "loose",
            PLATE,
            "join boss on plate.top { centred = true, lift = 6 mm }",
            false,
            "`boss` is joined on `plate` but does not touch it: 6 mm clear of plate.top",
        ),
        (
            "close",
            WALL,
            "join rib on shelf.top { centred = true, back = 20 mm }",
            true,
            "`rib` rests on one face only, 20 mm clear of wall.front",
        ),
        (
            "seated",
            WALL,
            "join rib on wall.front, shelf.top { centred = true }",
            true,
            "",
        ),
        (
            "middle",
            PLATE,
            "join boss on plate.top { left = (plate.length - boss.length) / 2, front = 5 mm }",
            true,
            "write `centred = true` in its place",
        ),
    ] {
        let text = run(name, "verify", &format!("{body}  {place}"));
        assert_eq!(
            text.contains("\npass: ") || text.starts_with("pass: "),
            pass,
            "{text}"
        );
        assert!(text.contains(wanted), "{wanted}\n{text}");
        assert_eq!(
            wanted.is_empty(),
            !text.contains("note: ") && pass,
            "{text}"
        );
    }
}

#[test]
fn a_told_join_puts_the_thing_back() {
    for (body, name) in [
        (
            format!("{WALL}  join rib on wall {{ left = 76 mm, bottom = 10 mm, back = 10 mm }}"),
            "rib",
        ),
        (
            format!("{PLATE}  join boss on plate.top {{ right = 7 mm, front = 11 mm }}"),
            "boss",
        ),
    ] {
        let first = run("there", "read", &body);
        let line = first
            .lines()
            .find(|line| line.contains(&format!("`join {name} ")));
        let line = line.unwrap();
        let join = line.split('`').nth(1).unwrap();
        let at = body.find(&format!("  join {name} ")).unwrap();
        let again = run("again", "read", &format!("{}  {join}", &body[..at]));
        assert!(again.contains(line), "{join}\n{line}\n{again}");
    }
}
