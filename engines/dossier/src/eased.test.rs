use std::collections::BTreeMap;

use arc_design::{Design, Library};

use super::easier;
use crate::{Format, Inputs, Open, Sheets, dossier};

const BELT: &str = "arc 0.1.0

use std/belt

part sums {
  belt = v_belt { power = 3 kW, speed = 1450 rpm, ratio = 2.5, hours = 20000 h CHANGE }
}
";

fn read(change: &str) -> Design {
    let text = BELT.replace("CHANGE", change);
    let library = Library::load("fan.arcl", &|_| Some(text.clone())).unwrap();
    arc_design::design(&library, None).unwrap().0
}

fn told(design: &Design) -> String {
    let sheets = Sheets {
        made: Vec::new(),
        bought: Vec::new(),
    };
    let inputs = Inputs {
        file: "fan.arcl",
        design,
        bodies: &[],
        sheets: &sheets,
        studies: &[],
        open: &[],
        faults: &[],
        views: &[],
    };
    String::from_utf8(dossier(&inputs, Format::Typ).unwrap()).unwrap()
}

#[test]
fn a_requirement_the_design_lowers_is_told_with_its_price() {
    let design = read(", change = 900 h assumed \"belts are cheap here\"");
    let found = easier(&design);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].contains("belt.change 900 h for the usual 20000 h"),
        "{found:?}"
    );
    let text = told(&design);
    assert!(text.contains("Requirements made easier by a decision"));
    assert!(text.contains("Belt change"), "{text}");
    assert!(text.contains("of the usual value") && text.contains("belts are cheap here"));
}

#[test]
fn a_requirement_left_alone_or_made_harder_is_not_told() {
    assert!(easier(&read("")).is_empty());
    assert!(!told(&read("")).contains("Requirements made easier"));
    assert!(easier(&read(", change = 20000 h")).is_empty());
}

#[test]
fn an_open_point_is_said_beside_the_checks_that_hold() {
    let design = read(", change = 900 h");
    let sheets = Sheets {
        made: Vec::new(),
        bought: Vec::new(),
    };
    let open = [Open {
        name: "slip".to_owned(),
        why: "nothing works it out".to_owned(),
    }];
    let inputs = Inputs {
        file: "fan.arcl",
        design: &design,
        bodies: &[],
        sheets: &sheets,
        studies: &[],
        open: &open,
        faults: &[],
        views: &[],
    };
    let text = String::from_utf8(dossier(&inputs, Format::Typ).unwrap()).unwrap();
    assert!(text.contains("the points below are still open"));
    assert!(!text.contains("checks hold."), "{text}");
}

#[test]
fn a_symbol_the_report_chose_names_one_thing_only() {
    let text = told(&read(""));
    let mut seen: BTreeMap<&str, &str> = BTreeMap::new();
    let steps = text.split("#step(title: \"").skip(1);
    let steps = steps.filter_map(|step| {
        let (title, rest) = step.split_once("\", sign: $")?;
        Some((rest.split_once("$,")?.0, title))
    });
    for (sign, title) in steps.filter(|(sign, _)| sign.starts_with('k') || sign.starts_with('l')) {
        let known = *seen.entry(sign).or_insert(title);
        assert_eq!(known, title, "{sign}");
    }
    assert!(!seen.is_empty());
}
