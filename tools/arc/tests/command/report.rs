use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const RIG: &str = r#"arc 0.1.0

use std/drive
use std/key
use std/life
use std/bearing

part rig {
  about = "turns a drum for a hoist"
  LANGUAGE
  in power = 5.5 kW given "brief, page 1"
  in speed = 200 rpm given "brief, page 1"
  in hours = HOURS assumed "two years in two shifts"
  drum_pull = 2 * power / (speed * 200 mm) * 1 rad
  teeth = gear_strength { torque = 60 Nm, module = 3 mm, teeth = 24, mate_teeth = 72, width = 40 mm, hardness = 250 }
  life = bearing_life { size = "6210", speed = speed, radial = 4 kN, hours = hours }
  one = key_size { d = 30 mm }
  two = key_size { d = 30 mm }
  three = key_size { d = 30 mm }
  check drum_pull <= 9 kN, "the rope is pulled apart"
}
"#;

fn place() -> PathBuf {
    let place = crate::place::own(module_path!()).join("report");
    fs::create_dir_all(&place).unwrap();
    place
}

fn whole(name: &str, hours: &str, language: &str) -> String {
    let text = RIG.replace("HOURS", hours).replace("LANGUAGE", language);
    let file = place().join(format!("{name}.arcl"));
    fs::write(&file, text).unwrap();
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .args(["render", file.to_str().unwrap(), "--to", "typ"])
        .output()
        .unwrap();
    let said = String::from_utf8([done.stdout, done.stderr].concat()).unwrap();
    assert!(done.status.success(), "{said}");
    fs::read_to_string(file.with_extension("dossier.typ")).unwrap()
}

fn report(name: &str, hours: &str, language: &str) -> String {
    let text = whole(name, hours, language);
    text.split("\n#show: dossier").nth(1).unwrap().to_owned()
}

fn heads(text: &str) -> Vec<&str> {
    let marks = ["#part(", "#chapter(", "#section("];
    let head = |line: &&str| marks.iter().any(|mark| line.starts_with(mark));
    text.lines().filter(head).collect()
}

fn line<'t>(text: &'t str, has: &str) -> &'t str {
    let found = text.split("\n#").find(|one| one.contains(has));
    found.unwrap_or_else(|| panic!("no {has} in {text}"))
}

#[test]
fn verdicts_come_first_and_heads_are_plain_words() {
    let text = report("plain", "9000 h", "");
    let heads = heads(&text);
    let place = |head: &str| heads.iter().position(|one| one.contains(head)).unwrap();
    assert!(place("Overview") < place("#chapter(\"1\""), "{heads:?}");
    assert!(place("#chapter(") < place("Conclusion"), "{heads:?}");
    for part in [
        "Contact and bending strength of steel spur",
        "Assumed values",
    ] {
        place(part);
    }
    let paths = ["\"teeth\"", "\"life\"", "\"one\"", "_"];
    let named = |head: &&str| paths.iter().any(|path| head.contains(path));
    assert!(!heads.iter().any(named), "{heads:?}");
}

#[test]
fn a_sum_that_repeats_takes_one_row() {
    let text = report("folded", "9000 h", "");
    let rows: Vec<&str> = text
        .lines()
        .filter(|line| line.contains("slot sizes"))
        .collect();
    assert_eq!(rows.len(), 1, "{text}");
    assert!(rows[0].ends_with("[#\"3\"]),"), "{rows:?}");
}

#[test]
fn a_failed_check_stands_before_the_calculation() {
    let text = report("failed", "90000 h", "");
    let first = text.split("#chapter(").next().unwrap();
    assert!(first.contains("1 of "), "{first}");
    assert!(first.contains("#alarm(\"fails\")"), "{first}");
    assert!(first.contains("\u{2265} \"90000\""), "{first}");
}

#[test]
fn a_step_holds_its_symbol_formula_numbers_and_the_words_for_them() {
    let text = report("formula", "9000 h", "");
    let contact = line(&text, "title: \"Contact\"");
    let formula = ["sign: $sigma_(H)$", "sqrt(", "\"MPa\""];
    assert!(
        formula.iter().all(|part| contact.contains(part)),
        "{contact}"
    );
    let life = line(&text, "Values to start from: How many hours");
    assert!(life.contains("[$n$]") && life.contains("Speed"), "{life}");
}

#[test]
fn a_term_that_is_zero_in_this_design_leaves_its_formula() {
    let text = report("idle", "9000 h", "");
    let steps = text.split("\n#step(").skip(1);
    let formulas = steps.filter_map(|step| step.split("formula:").nth(1));
    let idle: Vec<&str> = formulas.filter(|one| one.contains("\"0\" dot")).collect();
    assert!(idle.is_empty(), "{idle:?}");
}

#[test]
fn the_report_speaks_the_language_of_the_sheet() {
    let text = report("tongue", "9000 h", "cad = { language = \"vi\" }");
    let english = ["Checks", "Overview", "strength", "Assumed", "Sizes"];
    let heads = heads(&text);
    assert!(heads.len() > 5, "{text}");
    let left = |head: &&str| english.iter().any(|word| head.contains(word));
    assert!(!heads.iter().any(left), "{heads:?}");
}

#[test]
fn a_look_changes_the_page_and_never_the_content() {
    fs::write(
        place().join("firm.typ"),
        "#let step(..one) = []\n#let dossier(body) = { set page(\"a5\"); body }\n",
    )
    .unwrap();
    let plain = whole("page", "9000 h", "");
    let firm = whole("page", "9000 h", "dossier = { look = \"firm.typ\" }");
    let mark = "\n#show: dossier";
    let (look, content) = firm.split_once(mark).unwrap();
    assert!(look.ends_with("set page(\"a5\"); body }\n"), "{look}");
    assert_eq!(plain.split_once(mark).unwrap().1, content);
}

const PLAN: &str = include_str!("../words/plan.arcl");
const REDUCER: &str = include_str!("../words/reducer.arcl");
const UNITS: [&str; 15] = [
    "dxf", "mm", "kg", "h", "rpm", "um", "mrad", "min", "kw", "nm", "deg", "rad", "mps", "cm", "ms",
];

fn letters(text: &str) -> impl Iterator<Item = String> {
    let words = text.split(|one: char| !one.is_ascii_alphabetic());
    words.filter(|word| word.len() > 1).map(str::to_lowercase)
}

fn authored(text: &str) -> Vec<String> {
    let quoted = text.split('"').skip(1).step_by(2);
    let named = text.lines().filter_map(|line| {
        let line = line
            .strip_prefix("  ")
            .or_else(|| line.strip_prefix("part "))?;
        let name = line.split([' ', '{']).next()?;
        (!name.is_empty() && !line.starts_with(' ')).then_some(name)
    });
    quoted.chain(named).flat_map(letters).collect()
}

fn english() -> HashSet<String> {
    let root = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let mut said = HashSet::new();
    let mut theirs = HashSet::new();
    for (folder, kind) in [("std/parts", "arcl"), ("engines/dossier/src", "rs")] {
        for entry in fs::read_dir(root.join(folder)).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|one| one == kind) {
                said.extend(letters(&fs::read_to_string(path).unwrap()));
            }
        }
    }
    for table in [
        "std/vi.txt",
        "engines/dossier/src/vi.txt",
        "engines/cad/data/language/vi.txt",
    ] {
        let text = fs::read_to_string(root.join(table)).unwrap();
        for (key, value) in text.lines().filter_map(|line| line.split_once(" = ")) {
            said.extend(letters(key));
            theirs.extend(letters(value));
        }
    }
    let author: HashSet<String> = [PLAN, REDUCER]
        .iter()
        .flat_map(|text| authored(text))
        .collect();
    let units = UNITS.map(str::to_owned);
    let kept =
        |word: &String| !theirs.contains(word) && !author.contains(word) && !units.contains(word);
    said.into_iter().filter(kept).collect()
}

fn spoken(text: &str) -> Vec<String> {
    let text: String = text.split('$').step_by(2).collect();
    let marks = ["#\"", "title: \"", "say: \"", "why: \"", "], \""];
    let mut out = Vec::new();
    for mark in marks {
        for piece in text.split(mark).skip(1) {
            let mut said = String::new();
            let mut letters = piece.chars();
            while let Some(one) = letters.next() {
                match one {
                    '\\' => said.extend(letters.next()),
                    '"' => break,
                    one => said.push(one),
                }
            }
            out.push(said);
        }
    }
    out
}

#[test]
fn a_report_in_vietnamese_has_no_english_from_the_engine() {
    let folder = place().join("words");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("plan.arcl"), PLAN).unwrap();
    let file = folder.join("reducer.arcl");
    fs::write(&file, REDUCER).unwrap();
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .args(["render", file.to_str().unwrap(), "--to", "typ"])
        .output()
        .unwrap();
    assert!(
        done.status.success(),
        "{}",
        String::from_utf8_lossy(&done.stderr)
    );
    let text = fs::read_to_string(file.with_extension("dossier.typ")).unwrap();
    let body = text.split("\n#show: dossier").nth(1).unwrap();
    let english = english();
    let file = |said: &String| !said.contains(' ') && said.contains('.');
    let left = |said: &String| {
        let mut words = said.split(|one: char| !one.is_ascii_alphabetic());
        let shown = |word: &str| word.chars().skip(1).all(|one| one.is_ascii_lowercase());
        words.any(|word| shown(word) && english.contains(&word.to_lowercase()))
    };
    let said = spoken(body);
    assert!(said.len() > 500, "{}", said.len());
    let leaks: Vec<String> = said
        .into_iter()
        .filter(|said| !file(said) && left(said))
        .collect();
    assert!(
        leaks.is_empty(),
        "{} phrases are left in English:\n{}",
        leaks.len(),
        leaks.join("\n")
    );
}

#[test]
fn verify_names_the_std_check_for_a_message_the_sheet_cannot_say() {
    let text = RIG
        .replace("HOURS", "9000 h")
        .replace("LANGUAGE", "cad = { language = \"vi\" }")
        .replace(
            "  check drum_pull",
            "  check teeth.contact <= teeth.contact_limit, \"rang bi tro\"\n  check drum_pull",
        );
    let file = place().join("unsaid.arcl");
    fs::write(&file, text).unwrap();
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .args(["verify", file.to_str().unwrap()])
        .output()
        .unwrap();
    let said = String::from_utf8([done.stdout, done.stderr].concat()).unwrap();
    let note = |say: &str| {
        let line = said.lines().find(|line| line.contains(say));
        line.unwrap_or_else(|| panic!("{said}")).to_owned()
    };
    let pits = note("\"rang bi tro\"");
    assert!(pits.contains("`rig.teeth` from std"), "{pits}");
    assert!(pits.contains("the tooth faces pit"), "{pits}");
    assert!(
        note("\"the rope is pulled apart\"").ends_with("as written"),
        "{said}"
    );
}
