use std::collections::BTreeSet;
use std::process::Command;

use arc::{Group, entries, terms};

fn search(words: &str) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_arc"))
        .arg("search")
        .args(words.split(' '))
        .output()
        .map(|out| out.stdout)
        .unwrap_or_default();
    String::from_utf8(out).unwrap_or_default()
}

#[test]
fn every_term_is_whole_single_and_leads_somewhere() {
    let all = terms();
    let names: BTreeSet<&str> = all.iter().map(|term| term.name).collect();
    assert_eq!(names.len(), all.len());
    for term in &all {
        for cell in [term.local, term.said, term.means, term.settle, term.find] {
            assert!(!cell.is_empty(), "{}", term.name);
        }
    }
}

#[test]
fn every_term_points_at_a_part_by_its_own_name_or_a_word_arc_knows() {
    let mut known: BTreeSet<String> = BTreeSet::new();
    for entry in entries() {
        known.insert(entry.name.to_lowercase());
        if let Some(file) = entry.place.strip_prefix("use ") {
            known.insert(file.to_owned());
            known.extend(file.split('/').map(str::to_owned));
        }
        if matches!(entry.group, Group::Part | Group::Rule) {
            continue;
        }
        let text = format!("{} {} {}", entry.form, entry.note, entry.place).to_lowercase();
        let words = text.split(|one: char| !(one.is_alphanumeric() || one == '_'));
        known.extend(words.map(str::to_owned));
    }
    let lost: Vec<&str> = terms()
        .iter()
        .map(|term| term.find)
        .filter(|word| *word != "guide")
        .filter(|word| {
            !word
                .to_lowercase()
                .split(' ')
                .all(|one| known.contains(one))
        })
        .collect();
    assert!(lost.is_empty(), "{lost:?}");
}

#[test]
fn plain_words_reach_the_right_term() {
    let asked = [
        (
            "oil keeps dripping where the shaft comes out",
            "rotary shaft seal",
        ),
        ("the wheel slips on the shaft", "parallel key"),
        ("it wobbles when spinning", "runout"),
        ("make the sharp edges round", "round"),
        ("the shelf bends too much under weight", "deflection"),
        ("hide the bolt head", "counterbore"),
        ("the rod slides out sideways", "circlip"),
        ("it snapped after a few months", "fatigue"),
        ("motor is too fast and weak", "speed reducer"),
        ("show me the inside", "section view"),
        ("numbers in circles", "balloon"),
        (
            "the workshop cannot reach it with the cutter",
            "tool access",
        ),
        ("must fit in a small space", "design envelope"),
        ("shaking at high speed", "dynamic balance"),
        ("cover leaks between the two halves", "gasket"),
        ("phớt chắn dầu", "rotary shaft seal"),
        ("xline 45", "mitre line"),
        ("flip it to the other side", "mirror image"),
        ("trim many lines at once", "fence selection"),
        ("smooth join between two ends", "blend curve"),
        (
            "number with a thick line under it",
            "balloon with underlined number",
        ),
        ("LM and PQ must be the same", "parametric constraint"),
        ("sizes are too close", "dimension spacing"),
        (
            "the worm does not fit through the hole",
            "bearing cartridge",
        ),
        ("bom", "bill of materials"),
        ("hole chart", "hole table"),
        ("the numbers are out of order", "renumbering"),
        ("radius whose centre is off the paper", "jogged radius"),
        ("pick all red lines", "quick select"),
        ("how do i change the oil", "oil plug"),
        ("print to pdf", "plot"),
        ("GCTANGENT", "geometric constraint"),
    ];
    let missed: Vec<_> = asked
        .iter()
        .filter(|(words, term)| {
            let known = format!("{term} (");
            !search(words)
                .lines()
                .any(|line| line == *term || line.starts_with(&known))
        })
        .collect();
    assert!(missed.is_empty(), "{missed:?}");
}

#[test]
fn a_local_name_is_shown_only_to_who_asks_in_that_language() {
    let plain = search("tapped hole");
    assert!(plain.contains("tapped hole\n"), "{plain}");
    assert!(!plain.contains("lỗ ren"), "{plain}");
    let local = search("lỗ ren");
    assert!(local.contains("tapped hole (lỗ ren)"), "{local}");
}
