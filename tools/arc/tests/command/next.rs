use std::fs;
use std::process::Command;

fn run(args: &[&str], name: &str, body: &str) -> String {
    let path = crate::place::own(module_path!()).join(format!("next_{name}.arcl"));
    fs::write(&path, format!("arc 0.1.0\n\n{body}")).unwrap();
    let (verb, rest) = args.split_first().unwrap();
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .arg(verb)
        .arg(&path)
        .args(rest)
        .output()
        .unwrap();
    String::from_utf8([done.stdout, done.stderr].concat()).unwrap()
}

fn hints(text: &str) -> Vec<&str> {
    text.lines()
        .filter(|line| line.starts_with("next: "))
        .collect()
}

const HOOK: &str = r#"part hook {
  in load = 20 kN given "brief"
  in wear_allowance = 1 mm assumed "normal use"
  in idle = 3 mm assumed "nobody uses it"
  stem = cylinder { d = 30 mm, length = 80 mm }
  check stem.d - 2 * wear_allowance > 25 mm, "too thin"
}
"#;

const LOOK: &str = "next: search \"hook wear allowance mm\" in the library or a handbook, then write wear_allowance = VALUE given \"SOURCE, page\"";

#[test]
fn an_assumption_that_carries_something_brings_its_own_search() {
    for body in [HOOK.to_owned(), HOOK.replace("25 mm", "29 mm")] {
        assert_eq!(hints(&run(&["verify"], "hook", &body)), [LOOK]);
    }
    assert_eq!(
        hints(&run(&["read", "hook.wear_allowance"], "hook_read", HOOK)),
        [LOOK]
    );
    let json = run(&["verify", "--json"], "hook_json", HOOK);
    let json: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(json["next"], serde_json::json!([LOOK]));
}

#[test]
fn a_design_with_nothing_open_gets_no_hint() {
    let body = HOOK.replace("assumed", "given");
    assert!(hints(&run(&["verify"], "sure", &body)).is_empty());
    assert!(hints(&run(&["read", "hook.load"], "sure_read", &body)).is_empty());
}

#[test]
fn a_fault_points_at_the_page_or_command_that_settles_it() {
    let plate = |word: &str| {
        format!(
            "use std/hole\n\npart p {{\n  b = block {{ length = 100 mm, width = 60 mm, height = 10 mm }}\n  h = hole {{ d = 20 mm, depth = 10 mm }}\n  join h {word} b.top {{ at = 30 mm }}\n}}\n"
        )
    };
    let cases = [
        (
            "part t {\n  b = extrude { length = 5 mm, outline = [[0 mm, 0 mm], [9 mm, 0 mm, 8 mm], [9 mm, 2 mm]] }\n}\n"
                .to_owned(),
            "`arc search outlines`",
        ),
        (
            "part t {\n  b = cylinder { d = 5 mm, long = 9 mm }\n}\n".to_owned(),
            "`arc search cylinder`",
        ),
        (plate("into"), "`arc search joins`"),
        (plate("on"), "says where each hole and solid landed"),
    ];
    for (index, (body, wanted)) in cases.iter().enumerate() {
        let text = run(&["verify"], &format!("fault{index}"), body);
        let found = hints(&text);
        assert!(
            found.len() == 1 && found[0].contains(wanted),
            "{wanted}\n{text}"
        );
    }
}

#[test]
fn a_first_sheet_and_a_strange_drawing_bring_their_page() {
    let draw = |name: &str, body: &str| run(&["render", "--to", "dxf"], name, body);
    let plain = "part first {\n  b = block { length = 90 mm, width = 60 mm, height = 8 mm }\n}\n";
    let chosen = plain.replace("}\n}", "}\n  cad = { hidden = false }\n}");
    let text = draw("first", plain);
    assert_eq!(hints(&text).len(), 1, "{text}");
    assert!(hints(&text)[0].contains("`arc --skill draw`"), "{text}");
    assert!(hints(&draw("second", &chosen)).is_empty());
    let sheet = crate::place::own(module_path!()).join("next_first.dxf");
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .arg("read")
        .arg(&sheet)
        .arg("views")
        .output()
        .unwrap();
    let text = String::from_utf8(done.stdout).unwrap();
    assert!(text.contains("`arc --skill autocad`"), "{text}");
    for page in ["draw", "autocad", "build"] {
        let done = Command::new(env!("CARGO_BIN_EXE_arc"))
            .args(["--skill", page])
            .output()
            .unwrap();
        assert!(done.status.success() && done.stdout.starts_with(b"# "));
    }
}

#[test]
fn the_pages_a_hint_names_exist() {
    for words in [["search", "outlines"], ["search", "joins"]] {
        let done = Command::new(env!("CARGO_BIN_EXE_arc"))
            .args(words)
            .output()
            .unwrap();
        assert!(String::from_utf8(done.stdout).unwrap().starts_with("## "));
    }
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .args(["search", "choosing sizes"])
        .output()
        .unwrap();
    assert!(String::from_utf8(done.stdout).unwrap().contains("ordinate"));
}

#[test]
fn a_file_nobody_may_change_gets_no_hint() {
    assert_eq!(hints(&run(&["verify"], "mine", HOOK)), [LOOK]);
    let path = crate::place::own(module_path!()).join("next_mine.arcl");
    let whole = fs::metadata(&path).unwrap().permissions();
    let mut shut = whole.clone();
    shut.set_readonly(true);
    fs::set_permissions(&path, shut).unwrap();
    for args in [vec!["verify"], vec!["read", "hook.wear_allowance"]] {
        let (verb, rest) = args.split_first().unwrap();
        let done = Command::new(env!("CARGO_BIN_EXE_arc"))
            .arg(verb)
            .arg(&path)
            .args(rest)
            .output()
            .unwrap();
        let text = String::from_utf8([done.stdout, done.stderr].concat()).unwrap();
        assert!(hints(&text).is_empty(), "{text}");
    }
    fs::set_permissions(&path, whole).unwrap();
}

#[test]
fn a_page_shows_its_index_and_gives_one_section() {
    let skill = |args: &[&str]| {
        let done = Command::new(env!("CARGO_BIN_EXE_arc"))
            .arg("--skill")
            .args(args)
            .output()
            .unwrap();
        (
            done.status.success(),
            String::from_utf8(done.stdout).unwrap(),
        )
    };
    for page in [
        "guide", "calc", "draw", "sheet", "checks", "autocad", "build",
    ] {
        let (_, short) = skill(&[page]);
        let (_, all) = skill(&[page, "all"]);
        assert!(
            short.starts_with("# ") && short.contains("Sections: "),
            "{page}"
        );
        assert!(short.len() <= all.len(), "{page}");
        let index = short
            .split("Sections: ")
            .nth(1)
            .unwrap()
            .split("\n\n")
            .next()
            .unwrap();
        let keys: Vec<&str> = index
            .lines()
            .skip(1)
            .map(|line| line.get(2..).unwrap().split(':').next().unwrap())
            .collect();
        let mut unique = keys.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), keys.len(), "{page}: {keys:?}");
        let mut every = String::new();
        for key in &keys {
            let (done, text) = skill(&[page, key]);
            assert!(done && text.starts_with("## "), "{page} {key}");
            assert!(all.contains(&text), "{page} {key}");
            every.push_str(&text);
        }
        assert!(
            all.ends_with(&every),
            "{page}: every section, in order, makes the whole page"
        );
    }
    let (_, two) = skill(&["sheet", "marks", "tables"]);
    assert!(two.starts_with("## Marks") && two.contains("## Tables and title block"));
    let (done, _) = skill(&["sheet", "nowhere"]);
    assert!(!done);
}
