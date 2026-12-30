use arc_compiler::check::{JOIN_WORDS, join_table};
use arc_machine::machine;

const GUIDE: &str = include_str!("../../../docs/language.md");
const THINGS: &str = r#"use std.mcad.drives.gear.{gear}
use std.mcad.shape.{block, cylinder, tube}

pub part Slot() { pocket = cut(cylinder(d: 6 mm, length: 6 mm)) }

pub part Try() {
    plate = block(length: 160 mm, width: 80 mm, height: 60 mm)
    shaft = cylinder(d: 30 mm, length: 120 mm)
    pin = cylinder(d: 6 mm, length: 20 mm)
    rib = block(length: 20 mm, width: 6 mm, height: 10 mm)
    ring = tube(d: 50 mm, bore: 30 mm, length: 10 mm)
    boss = cylinder(d: 20 mm, length: 10 mm)
    slot = Slot()
    pinion = gear(module: 2 mm, teeth: 20, width: 20 mm, bore: 20 mm)
    wheel = gear(module: 2 mm, teeth: 40, width: 20 mm, bore: 20 mm)
"#;

fn named(example: &str, thing: &str) -> bool {
    example.split(|one: char| !one.is_alphanumeric()).any(|word| word == thing)
}

#[test]
fn every_example_of_a_join_option_builds() {
    let mut wrong = Vec::new();
    for word in JOIN_WORDS {
        let used = |line: &&str| {
            line.strip_prefix("    ")
                .and_then(|line| line.split_once(" = "))
                .is_none_or(|(thing, _)| named(word.example, thing))
        };
        let things: String = THINGS.lines().filter(used).map(|line| format!("{line}\n")).collect();
        let stands = if word.example.contains("on rib") { "    join rib on plate.top { centred = true }\n" } else { "" };
        let text = format!("{things}{stands}    {}\n}}\n", word.example);
        let read = |name: &str| (name == "try.arcl").then(|| text.clone());
        let made = machine("try.arcl", &read, None);
        wrong.extend(made.err().map(|err| format!("{}: {err}", word.example)));
        assert!(named(word.example, word.name), "{}", word.example);
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn the_guide_has_the_whole_table_of_join_options() {
    let table = join_table();
    assert!(GUIDE.contains(&table), "put this table in docs/language.md, under Joins:\n{table}");
}
